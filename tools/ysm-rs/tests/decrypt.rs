//! 回归测试：三个样本（V1/V2/V3）解密结果必须与 C++ 版 YSMParser 一致。
use sha2::{Digest, Sha256};

fn load(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn v1_and_v2_extract_same_files() {
    for (file, hash) in [
        ("sample_v1.ysm", "a9c5c7183e22cbc73811ffaefa66bbc73e890e2744ba8d853a0de1a3feab9a08"),
        ("sample_v2.ysm", "e6d87810824b6c4d497162afca135c123d8299c2ea9c7627b6155ab0de22dc0e"),
    ] {
        let bytes = load(file);
        assert_eq!(&Sha256::digest(&bytes)[..], hex(hash).as_slice());
        let entries = ysm::parse(&bytes).unwrap();
        let mut names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
        names.sort();
        assert_eq!(
            names,
            [
                "animations/main.animation.json",
                "models/arm.json",
                "models/main.json",
                "textures/default.png",
                "ysm.json"
            ]
        );
        for e in &entries {
            if e.name.starts_with("models/") || e.name.ends_with(".json") {
                assert_eq!(e.data.first(), Some(&b'{'), "{} 不是 JSON", e.name);
            }
            if e.name.ends_with(".png") {
                assert_eq!(&e.data[1..4], b"PNG");
            }
        }
    }
}

#[test]
fn v3_stream_matches_cpp() {
    let bytes = load("sample_v3.ysm");
    let p = ysm::v3::open(&bytes).unwrap();
    assert_eq!(p.header.format, 32);
    assert_eq!(p.decompressed.len(), 2718);
    assert_eq!(
        hex("8285ff2ec6ba6e45ed3e55e092c2d97acfaf125bfbba46707bdc34923858c15c"),
        &Sha256::digest(&p.decompressed)[..]
    );
}

#[test]
fn v3_rejects_corrupted_file() {
    let mut bytes = load("sample_v3.ysm");
    let n = bytes.len();
    bytes[n / 2] ^= 0xFF;
    assert!(ysm::v3::open(&bytes).is_err());
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn v3_geometry_matches_reference() {
    let bytes = load("sample_v3_full.ysm");
    let payload = ysm::v3::open(&bytes).unwrap();
    let (geoms, textures, _) = ysm::v3geom::analyze(&payload).unwrap();

    let mut names: Vec<_> = geoms.iter().map(|g| g.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["arm", "main", "projectiles/arrow", "projectiles/spectral_arrow"]);

    let expect = [
        ("main", "9bc62bbe9fe871d17eb9e837f9846158a8ab759ff41268d66ee72c25ed4772de"),
        ("arm", "35dfaa89c0021a35f3d864a54b1ce967b4f43ea5d09159ffdb41eb0c450bee30"),
        ("projectiles/arrow", "0b20df2fd06514e74dc7e2b9f19fe11e6558ccab116324f2d1d99bc0838b1d2f"),
    ];
    for (name, hash) in expect {
        let g = geoms.iter().find(|g| g.name == name).unwrap();
        assert_eq!(hex(hash), &Sha256::digest(g.json.as_bytes())[..], "{name} 几何不一致");
    }

    // 贴图必须是原样 PNG，且只有一个
    assert_eq!(textures.len(), 1);
    assert_eq!(textures[0].format, 2);
    assert_eq!(&textures[0].data[1..4], b"PNG");
}

#[test]
fn v3_animations_match_reference() {
    let bytes = load("sample_v3_full.ysm");
    let payload = ysm::v3::open(&bytes).unwrap();
    let (_, _, anims) = ysm::v3geom::analyze(&payload).unwrap();

    let mut names: Vec<_> = anims.iter().map(|a| a.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["main", "projectiles/arrow", "projectiles/spectral_arrow"]);

    let main = anims.iter().find(|a| a.name == "main").unwrap();
    assert_eq!(
        hex("ce232e65da7c0a870ad3c7881a4ae3b6138d8bd7aa5d544572d2508f8877540c"),
        &Sha256::digest(main.json.as_bytes())[..]
    );
    // 关键规则抽样：长度按 /20、loop、catmullrom 的 pre/post、timeline、音效时间键
    assert!(main.json.starts_with(r#"{"format_version":"1.8.0","animations":{"idle":{"animation_length":2,"loop":true,"#));
    assert!(main.json.contains(r#""lerp_mode":"catmullrom""#));
    assert!(main.json.contains(r#""pre":0"#));
    assert!(main.json.contains(r#""timeline":{"0":["init"],"1":["step"]}"#));
    assert!(main.json.contains(r#""sound_effects":{"0.5":{"effect":"maid.idle"}}"#));

    let arrow = anims.iter().find(|a| a.name == "projectiles/arrow").unwrap();
    assert_eq!(
        hex("50aaca1411b41aae2e0650413ffa0fc058a71ae0f37813fbd1b846ca7dc0cf4c"),
        &Sha256::digest(arrow.json.as_bytes())[..]
    );
}

#[test]
fn v3_simple_animations() {
    let bytes = load("sample_v3.ysm");
    let payload = ysm::v3::open(&bytes).unwrap();
    let (_, _, anims) = ysm::v3geom::analyze(&payload).unwrap();
    assert_eq!(anims.len(), 1);
    assert_eq!(anims[0].name, "main");
    assert_eq!(
        r#"{"format_version":"1.8.0","animations":{"idle":{"animation_length":2,"loop":true,"bones":{"head":{"rotation":{"0.0":0,"1.0":[0,5,0],"2.0":0}}}},"walk":{"animation_length":1,"loop":true,"bones":{"body":{"rotation":{"0.0":0,"0.5":[0,0,5],"1.0":0}}}}}}"#,
        anims[0].json
    );
}
