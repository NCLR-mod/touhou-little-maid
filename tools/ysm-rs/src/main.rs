use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut skin: Option<String> = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "-i" | "--input" => input = args.next().map(PathBuf::from),
            "-o" | "--output" => output = args.next().map(PathBuf::from),
            "--skin" => skin = args.next(),
            "-h" | "--help" => {
                println!("用法: ysm-decrypt -i <文件.ysm|目录> -o <输出目录> [--skin <皮肤id>]");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("未知参数：{other}");
                return ExitCode::FAILURE;
            }
        }
    }
    let (Some(input), Some(output)) = (input, output) else {
        eprintln!("用法: ysm-decrypt -i <文件.ysm|目录> -o <输出目录> [--skin <皮肤id>]");
        return ExitCode::FAILURE;
    };
    let files = if input.is_dir() {
        match std::fs::read_dir(&input) {
            Ok(rd) => rd
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().map(|x| x == "ysm").unwrap_or(false))
                .collect::<Vec<_>>(),
            Err(e) => {
                eprintln!("读取目录失败：{e}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        vec![input.clone()]
    };
    if files.is_empty() {
        eprintln!("没有找到 .ysm 文件");
        return ExitCode::FAILURE;
    }
    let mut failed = 0;
    for f in files {
        match decrypt_one(&f, &output, skin.as_deref()) {
            Ok(n) => println!("OK   {} -> {} 个文件", f.display(), n),
            Err(e) => {
                failed += 1;
                eprintln!("FAIL {} : {e}", f.display());
            }
        }
    }
    if failed > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn decrypt_one(file: &Path, out_root: &Path, skin: Option<&str>) -> Result<usize, String> {
    let raw = std::fs::read(file).map_err(|e| format!("读取失败：{e}"))?;
    let bytes = &raw[..];
    let ver = ysm::version(&bytes).ok_or("不是 YSM 文件（缺少 YSGP 头）")?;
    if ver == 3 {
        return decrypt_v3(file, out_root, bytes, skin);
    }
    let entries = ysm::parse(&bytes)?;
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = out_root.join(&stem);
    for e in &entries {
        let mut p = dir.clone();
        for seg in e.name.split('/') {
            if seg.is_empty() || seg == "." || seg == ".." {
                continue;
            }
            p.push(seg);
        }
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
        }
        std::fs::write(&p, &e.data).map_err(|e| format!("写入 {:?} 失败：{e}", p))?;
    }
    if let Some(id) = skin {
        let mut has_tex = false;
        for e in &entries {
            let lower = e.name.to_ascii_lowercase();
            let target = if lower == "models/main.json" {
                Some(format!("{id}.json"))
            } else if lower.ends_with(".animation.json") {
                Some(format!("{id}.animation.json"))
            } else if lower.starts_with("textures/") && lower.ends_with(".png") && !has_tex {
                has_tex = true;
                Some(format!("{id}.png"))
            } else {
                None
            };
            if let Some(name) = target {
                let path = out_root.join(&name);
                std::fs::write(&path, &e.data).map_err(|e| format!("写入失败：{e}"))?;
                println!("  皮肤文件 → {}", path.display());
            }
        }
    }

    println!("  v{ver} → {}", dir.display());
    Ok(entries.len())
}

/// V3：先解出二进制模型流（下一阶段再做模型反推）。
fn decrypt_v3(file: &Path, out_root: &Path, bytes: &[u8], skin: Option<&str>) -> Result<usize, String> {
    let payload = ysm::v3::open(bytes)?;
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = out_root.join(&stem);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建目录失败：{e}"))?;
    std::fs::write(dir.join("_dbg_chacha.bin"), &payload.stage_chacha).ok();
    std::fs::write(dir.join("_dbg_mt.bin"), &payload.stage_mt).ok();
    let bin = dir.join("_decrypted.bin");
    std::fs::write(&bin, &payload.decompressed).map_err(|e| format!("写入失败：{e}"))?;
    println!("  v3 format={} 模型流 {} 字节 → {}", payload.header.format, payload.decompressed.len(), bin.display());
    let (geoms, textures, anims) = ysm::v3geom::analyze(&payload)?;
    for g in &geoms {
        let name = g.name.replace('/', "_");
        let path = dir.join(format!("{name}.json"));
        std::fs::write(&path, &g.json).map_err(|e| format!("写入失败：{e}"))?;
        println!("   几何 {:<24} {} 字节 → {}", g.name, g.json.len(), path.display());
    }
    if let Some(id) = skin {
        if let Some(main) = geoms.iter().find(|g| g.name == "main").or_else(|| geoms.first()) {
            let path = out_root.join(format!("{id}.json"));
            std::fs::write(&path, &main.json).map_err(|e| format!("写入失败：{e}"))?;
            println!("  皮肤几何 → {}", path.display());
        }
        if let Some(tex) = textures.iter().find(|t| t.name == "default").or_else(|| textures.first()) {
            let ext = match tex.format {
                1 => "bmp",
                3 => "jpg",
                4 => "webp",
                5 => "avif",
                _ => "png",
            };
            let path = out_root.join(format!("{id}.{ext}"));
            std::fs::write(&path, &tex.data).map_err(|e| format!("写入失败：{e}"))?;
            println!("  皮肤贴图 → {}", path.display());
        }
        if let Some(a) = anims.iter().find(|a| a.name == "main") {
            let path = out_root.join(format!("{id}.animation.json"));
            std::fs::write(&path, &a.json).map_err(|e| format!("写入失败：{e}"))?;
            println!("  皮肤动画 → {}", path.display());
        }
        for g in geoms.iter().filter(|g| g.name != "main") {
            let name = g.name.replace('/', "_");
            let path = out_root.join(format!("{id}_{name}.json"));
            std::fs::write(&path, &g.json).map_err(|e| format!("写入失败：{e}"))?;
            println!("  附属几何 {} → {}", g.name, path.display());
        }
    }

    for a in &anims {
        let safe = a.name.replace('/', "_");
        let path = dir.join(format!("anim_{safe}.json"));
        std::fs::write(&path, &a.json).map_err(|e| format!("写入失败：{e}"))?;
        println!("   动画 {:<24} {} 字节 → {}", a.name, a.json.len(), path.display());
    }
    if !textures.is_empty() {
        let tex_dir = dir.join("textures");
        std::fs::create_dir_all(&tex_dir).ok();
        for t in &textures {
            let ext = match t.format {
                1 => "bmp",
                3 => "jpg",
                4 => "webp",
                5 => "avif",
                _ => "png",
            };
            let safe: String = t.name.chars().map(|c| if c == '/' || c == '\\' { '_' } else { c }).collect();
            let path = tex_dir.join(format!("{safe}.{ext}"));
            std::fs::write(&path, &t.data).map_err(|e| format!("写入贴图失败：{e}"))?;
            let magic = &t.data[..t.data.len().min(8)];
            println!("   贴图 {:<24} {} 字节 format={} magic={:02X?}", t.name, t.data.len(), t.format, magic);
        }
    }
    for m in &payload.header.player_models {
        println!("  玩家模型：{m}");
    }
    Ok(1)
}
