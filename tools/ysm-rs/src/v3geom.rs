//! V3 二进制模型流 → Bedrock `minecraft:geometry` JSON。
//! 对应 C++ 的 deserializeModern / ParseModels / restore_blockbench_cube。
//! 这一层只做几何；动画、贴图、控制器在此仅需被正确跳过。

use crate::v3::V3Payload;

// ---------------- 基础读取 ----------------

struct R<'a> {
    d: &'a [u8],
    o: usize,
}

impl<'a> R<'a> {
    fn new(d: &'a [u8]) -> Self {
        Self { d, o: 0 }
    }
    fn need(&self, n: usize) -> Result<(), String> {
        if self.o + n > self.d.len() {
            return Err(format!("模型流在 {:#X} 处越界（需要 {} 字节）", self.o, n));
        }
        Ok(())
    }
    fn byte(&mut self) -> Result<u8, String> {
        self.need(1)?;
        let b = self.d[self.o];
        self.o += 1;
        Ok(b)
    }
    fn varint(&mut self) -> Result<u64, String> {
        let mut v = 0u64;
        let mut shift = 0;
        loop {
            let b = self.byte()?;
            v |= ((b & 0x7F) as u64) << shift;
            shift += 7;
            if b & 0x80 == 0 {
                break;
            }
            if shift > 63 {
                return Err("varint 过长".into());
            }
        }
        Ok(v)
    }
    fn u32(&mut self) -> Result<u32, String> {
        self.need(4)?;
        let v = u32::from_le_bytes(self.d[self.o..self.o + 4].try_into().unwrap());
        self.o += 4;
        Ok(v)
    }
    fn f32(&mut self) -> Result<f32, String> {
        self.need(4)?;
        let v = f32::from_le_bytes(self.d[self.o..self.o + 4].try_into().unwrap());
        self.o += 4;
        Ok(v)
    }
    fn string(&mut self) -> Result<String, String> {
        let n = self.varint()? as usize;
        if n == 0 {
            return Ok(String::new());
        }
        self.need(n)?;
        let s = String::from_utf8_lossy(&self.d[self.o..self.o + n]).into_owned();
        self.o += n;
        Ok(s)
    }
    fn blob(&mut self) -> Result<(), String> {
        let n = self.varint()? as usize;
        self.need(n)?;
        self.o += n;
        Ok(())
    }
    fn vec_blob(&mut self) -> Result<Vec<u8>, String> {
        let n = self.varint()? as usize;
        self.need(n)?;
        let v = self.d[self.o..self.o + n].to_vec();
        self.o += n;
        Ok(v)
    }
    fn v3(&mut self) -> Result<V3, String> {
        Ok(V3 { x: self.f32()?, y: self.f32()?, z: self.f32()? })
    }
}

// ---------------- 向量 / 矩阵 ----------------

#[derive(Clone, Copy, Debug, Default)]
pub struct V3 {
    x: f32,
    y: f32,
    z: f32,
}

impl V3 {
    fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    fn add(self, o: V3) -> V3 {
        V3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    fn sub(self, o: V3) -> V3 {
        V3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    fn mul(self, s: f32) -> V3 {
        V3::new(self.x * s, self.y * s, self.z * s)
    }
    fn mulv(self, o: V3) -> V3 {
        V3::new(self.x * o.x, self.y * o.y, self.z * o.z)
    }
    fn div(self, s: f32) -> V3 {
        V3::new(self.x / s, self.y / s, self.z / s)
    }
    fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    fn cross(self, o: V3) -> V3 {
        V3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    fn norm(self) -> V3 {
        let l = self.len();
        if l > 1e-8 {
            self.div(l)
        } else {
            V3::default()
        }
    }
    fn round(self) -> V3 {
        V3::new(self.x.round(), self.y.round(), self.z.round())
    }
    fn comp(self, i: usize) -> f32 {
        match i {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct M3 {
    col: [V3; 3],
}

impl M3 {
    fn det(&self) -> f32 {
        self.col[0].dot(self.col[1].cross(self.col[2]))
    }
    fn tmul(&self, v: V3) -> V3 {
        V3::new(self.col[0].dot(v), self.col[1].dot(v), self.col[2].dot(v))
    }
}

fn matrix_to_euler_xyz(m: &M3) -> V3 {
    let sy = (m.col[0].x * m.col[0].x + m.col[0].y * m.col[0].y).sqrt();
    let (x, y, z);
    if sy >= 1e-6 {
        x = m.col[1].z.atan2(m.col[2].z);
        y = (-m.col[0].z).atan2(sy);
        z = m.col[0].y.atan2(m.col[0].x);
    } else {
        x = (-m.col[2].y).atan2(m.col[1].y);
        y = (-m.col[0].z).atan2(sy);
        z = 0.0;
    }
    let d = 180.0f32 / std::f32::consts::PI;
    V3::new(x * d, y * d, z * d)
}

fn expected_uv_dirs(local_normal: V3) -> (V3, V3) {
    let n = local_normal.round();
    if n.x == -1.0 {
        (V3::new(0.0, 0.0, 1.0), V3::new(0.0, -1.0, 0.0))
    } else if n.x == 1.0 {
        (V3::new(0.0, 0.0, -1.0), V3::new(0.0, -1.0, 0.0))
    } else if n.y == 1.0 {
        (V3::new(-1.0, 0.0, 0.0), V3::new(0.0, 0.0, -1.0))
    } else if n.y == -1.0 {
        (V3::new(-1.0, 0.0, 0.0), V3::new(0.0, 0.0, 1.0))
    } else if n.z == -1.0 {
        (V3::new(-1.0, 0.0, 0.0), V3::new(0.0, -1.0, 0.0))
    } else if n.z == 1.0 {
        (V3::new(1.0, 0.0, 0.0), V3::new(0.0, -1.0, 0.0))
    } else {
        (V3::default(), V3::default())
    }
}

fn clean_val(v: f32) -> f32 {
    (v * 10000.0).round() / 10000.0
}

/// C++ `clean_number`：整数取整，否则保留 5 位。
fn clean_num(v: f32) -> f32 {
    if v.abs() < 1e-9 {
        return 0.0;
    }
    let ri = v.round();
    if (v - ri).abs() < 1e-6 {
        return ri;
    }
    (v * 100000.0).round() / 100000.0
}

// ---------------- 面 / 方块 ----------------

#[derive(Clone, Copy, Default)]
struct Vertex {
    p: V3,
    u: f32,
    v: f32,
}

#[derive(Clone, Copy, Default)]
struct Face {
    normal: V3,
    verts: [Vertex; 4],
}

#[derive(Clone, Copy)]
struct FaceInfo {
    n_w: V3,
    t_u: V3,
    t_v: V3,
    idx: usize,
}

#[derive(Default, Clone)]
struct UVBox {
    u: f32,
    v: f32,
    u_size: f32,
    v_size: f32,
}

#[derive(Default)]
struct BBCube {
    origin: V3,
    size: V3,
    pivot: V3,
    rotation: V3,
    uv: Vec<(&'static str, UVBox)>,
}

/// 从编译后的三角面反推 Blockbench 方块（对应 restore_blockbench_cube）。
fn restore_cube(faces: &[Face], inflate: f32, tex_w: i32, tex_h: i32) -> BBCube {
    let mut unique_pts: Vec<V3> = Vec::new();
    let mut candidate_axes: Vec<V3> = Vec::new();
    let mut infos: Vec<FaceInfo> = Vec::new();

    for (idx, f) in faces.iter().enumerate() {
        let mut verts = [V3::default(); 4];
        for i in 0..4 {
            verts[i] = f.verts[i].p.mul(16.0);
            let p = verts[i];
            unique_pts.push(V3::new(
                (p.x * 10000.0).round() / 10000.0,
                (p.y * 10000.0).round() / 10000.0,
                (p.z * 10000.0).round() / 10000.0,
            ));
        }

        let n_w = f.normal;
        let mut t_u = V3::default();
        let mut t_v = V3::default();
        let mut len_u = 0.0f32;
        let mut len_v = 0.0f32;
        for i in 0..4 {
            let j = (i + 1) % 4;
            let dx = verts[i].sub(verts[j]);
            let du = f.verts[i].u - f.verts[j].u;
            let dv = f.verts[i].v - f.verts[j].v;
            let len_dx = dx.len();
            if len_dx < 1e-5 {
                continue;
            }
            if du.abs() > 1e-5 && dv.abs() < 1e-5 {
                t_u = dx.div(len_dx).mul(if du > 0.0 { 1.0 } else { -1.0 });
                len_u = len_dx;
            }
            if dv.abs() > 1e-5 && du.abs() < 1e-5 {
                t_v = dx.div(len_dx).mul(if dv > 0.0 { 1.0 } else { -1.0 });
                len_v = len_dx;
            }
        }
        infos.push(FaceInfo { n_w, t_u, t_v, idx });

        const RELIABLE: f32 = 1e-3;
        candidate_axes.push(n_w);
        if t_u.len() > 0.5 && len_u >= RELIABLE {
            candidate_axes.push(t_u);
        }
        if t_v.len() > 0.5 && len_v >= RELIABLE {
            candidate_axes.push(t_v);
        }
    }

    let mut raw_axes: Vec<V3> = Vec::new();
    for v in &candidate_axes {
        let n = v.norm();
        if !raw_axes.iter().any(|a| n.dot(*a).abs() > 0.95) {
            raw_axes.push(n);
        }
        if raw_axes.len() == 3 {
            break;
        }
    }

    for axis in raw_axes.iter_mut() {
        let mut best = 0.95f32;
        let mut refined = *axis;
        for info in &infos {
            let al = info.n_w.norm().dot(*axis);
            if al.abs() > best && al.abs() < 1.0 - 1e-6 {
                best = al.abs();
                refined = info.n_w.norm().mul(if al > 0.0 { 1.0 } else { -1.0 });
            }
        }
        *axis = refined;
    }

    if raw_axes.len() == 1 {
        let n = raw_axes[0];
        let temp = if n.x.abs() < 0.9 { V3::new(1.0, 0.0, 0.0) } else { V3::new(0.0, 1.0, 0.0) };
        let u = n.cross(temp).norm();
        raw_axes.push(u);
        raw_axes.push(n.cross(u).norm());
    } else if raw_axes.len() == 2 {
        let w = raw_axes[0].cross(raw_axes[1]);
        if w.len() > 1e-5 {
            raw_axes.push(w.norm());
        }
    } else if raw_axes.is_empty() {
        raw_axes = vec![V3::new(1.0, 0.0, 0.0), V3::new(0.0, 1.0, 0.0), V3::new(0.0, 0.0, 1.0)];
    }

    const PERMS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    const SIGNS: [[f32; 3]; 8] = [
        [1.0, 1.0, 1.0],
        [1.0, 1.0, -1.0],
        [1.0, -1.0, 1.0],
        [1.0, -1.0, -1.0],
        [-1.0, 1.0, 1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [-1.0, -1.0, -1.0],
    ];

    let mut best_score = f32::NEG_INFINITY;
    let mut best_rot = M3::default();
    let mut best_euler = V3::default();
    let mut min_euler_sum = f32::INFINITY;

    for p in PERMS {
        for s in SIGNS {
            let mut mat = M3::default();
            for i in 0..3 {
                mat.col[i] = raw_axes[p[i]].mul(s[i]);
            }
            if mat.det() < 0.9 {
                continue;
            }
            let mut rot = M3::default();
            rot.col[0] = mat.col[0].norm();
            let proj = rot.col[0].mul(mat.col[1].dot(rot.col[0]));
            rot.col[1] = mat.col[1].sub(proj).norm();
            rot.col[2] = rot.col[0].cross(rot.col[1]).norm();

            let mut score = 0.0f32;
            for info in &infos {
                let n_local = rot.tmul(info.n_w);
                let tu_local = rot.tmul(info.t_u);
                let tv_local = rot.tmul(info.t_v);
                let (exp_u, exp_v) = expected_uv_dirs(n_local);
                score += tu_local.dot(exp_u).abs();
                score += tv_local.dot(exp_v).abs();
            }

            let better = score > best_score + 1e-4;
            if !better && (score - best_score).abs() > 1e-4 {
                continue;
            }
            let euler = matrix_to_euler_xyz(&rot);
            let esum = euler.x.abs() + euler.y.abs() + euler.z.abs();
            if better {
                best_score = score;
                best_rot = rot;
                best_euler = euler;
                min_euler_sum = esum;
            } else if (score - best_score).abs() <= 1e-4 && esum < min_euler_sum {
                best_rot = rot;
                best_euler = euler;
                min_euler_sum = esum;
            }
        }
    }

    let mut lmin = V3::new(1e9, 1e9, 1e9);
    let mut lmax = V3::new(-1e9, -1e9, -1e9);
    for pt in &unique_pts {
        let lp = best_rot.tmul(*pt);
        lmin = V3::new(lmin.x.min(lp.x), lmin.y.min(lp.y), lmin.z.min(lp.z));
        lmax = V3::new(lmax.x.max(lp.x), lmax.y.max(lp.y), lmax.z.max(lp.z));
    }
    let local_center = V3::new(
        (lmin.x + lmax.x) / 2.0,
        (lmin.y + lmax.y) / 2.0,
        (lmin.z + lmax.z) / 2.0,
    );
    let dump_center = best_rot.col[0]
        .mul(local_center.x)
        .add(best_rot.col[1].mul(local_center.y))
        .add(best_rot.col[2].mul(local_center.z));
    let bb_pivot = V3::new(-dump_center.x, dump_center.y, dump_center.z);

    let mut size_signs = [1.0f32; 3];
    for ax in 0..3 {
        let local_ax = best_rot.col[ax];
        for info in &infos {
            let n_local = best_rot.tmul(info.n_w);
            let n_val = n_local.comp(ax);
            if n_val.abs() > 0.5 {
                let mut sum = V3::default();
                let raw = &faces[info.idx];
                for i in 0..4 {
                    sum = sum.add(raw.verts[i].p.mul(16.0));
                }
                let fc = sum.div(4.0);
                let off = fc.sub(dump_center);
                let d = off.dot(local_ax);
                if d.abs() > 1e-3 && d * n_val < 0.0 {
                    size_signs[ax] = -1.0;
                }
            }
        }
    }

    let bb_rot = V3::new(-best_euler.x, -best_euler.y, best_euler.z);

    let mut s_max = [0.0f32; 3];
    for pt in &unique_pts {
        let d = pt.sub(dump_center);
        for ax in 0..3 {
            s_max[ax] = s_max[ax].max(d.dot(best_rot.col[ax]).abs());
        }
    }
    let bb_size = V3::new(
        (s_max[0] * 2.0 - 2.0 * inflate) * size_signs[0],
        (s_max[1] * 2.0 - 2.0 * inflate) * size_signs[1],
        (s_max[2] * 2.0 - 2.0 * inflate) * size_signs[2],
    );
    let bb_origin = bb_pivot.sub(bb_size.div(2.0));

    let mut out = BBCube {
        origin: bb_origin,
        size: bb_size,
        pivot: bb_pivot,
        rotation: bb_rot,
        uv: Vec::new(),
    };

    for info in &infos {
        let n_local = best_rot.tmul(info.n_w);
        let tu_local = best_rot.tmul(info.t_u);
        let tv_local = best_rot.tmul(info.t_v);
        let (raw_u, raw_v) = expected_uv_dirs(n_local);
        let exp_u = raw_u.mulv(V3::new(size_signs[0], size_signs[1], size_signs[2]));
        let exp_v = raw_v.mulv(V3::new(size_signs[0], size_signs[1], size_signs[2]));

        let raw = &faces[info.idx];
        let mut u_min = 1e9f32;
        let mut v_min = 1e9f32;
        let mut u_max = -1e9f32;
        let mut v_max = -1e9f32;
        for i in 0..4 {
            let u = raw.verts[i].u * tex_w as f32;
            let v = raw.verts[i].v * tex_h as f32;
            u_min = u_min.min(u);
            u_max = u_max.max(u);
            v_min = v_min.min(v);
            v_max = v_max.max(v);
        }
        let mut u_start = u_min;
        let mut v_start = v_min;
        let mut u_sz = u_max - u_min;
        let mut v_sz = v_max - v_min;
        if tu_local.dot(exp_u) < -0.2 {
            u_start = u_max;
            u_sz = -u_sz;
        }
        if tv_local.dot(exp_v) < -0.2 {
            v_start = v_max;
            v_sz = -v_sz;
        }
        let box_ = UVBox {
            u: clean_val(u_start),
            v: clean_val(v_start),
            u_size: clean_val(u_sz),
            v_size: clean_val(v_sz),
        };
        let face_name = if n_local.dot(V3::new(1.0, 0.0, 0.0)) > 0.9 {
            Some("east")
        } else if n_local.dot(V3::new(-1.0, 0.0, 0.0)) > 0.9 {
            Some("west")
        } else if n_local.dot(V3::new(0.0, 1.0, 0.0)) > 0.9 {
            Some("up")
        } else if n_local.dot(V3::new(0.0, -1.0, 0.0)) > 0.9 {
            Some("down")
        } else if n_local.dot(V3::new(0.0, 0.0, 1.0)) > 0.9 {
            Some("south")
        } else if n_local.dot(V3::new(0.0, 0.0, -1.0)) > 0.9 {
            Some("north")
        } else {
            None
        };
        if let Some(name) = face_name {
            out.uv.push((name, box_));
        }
    }

    out
}

// ---------------- 跳过其它段 ----------------





fn skip_controllers(r: &mut R, format: u32) -> Result<(), String> {
    let n = r.varint()?;
    for _ in 0..n {
        r.string()?; // 控制器名
        r.string()?; // initial_state
        let states = r.varint()?;
        for _ in 0..states {
            r.string()?; // 状态名
            for _ in 0..2 {
                // animations / transitions：成对字符串
                let c = r.varint()?;
                for _ in 0..c {
                    r.string()?;
                    r.string()?;
                }
            }
            for _ in 0..2 {
                // on_entry / on_exit
                let c = r.varint()?;
                for _ in 0..c {
                    r.string()?;
                }
            }
            if r.varint()? != 0 {
                r.f32()?;
            } else {
                let c = r.varint()?;
                for _ in 0..c {
                    r.f32()?;
                    r.f32()?;
                }
            }
            r.varint()?; // blend_via_shortest_path
            if format > 26 {
                let c = r.varint()?;
                for _ in 0..c {
                    r.string()?;
                }
            }
        }
    }
    Ok(())
}

fn skip_image(r: &mut R) -> Result<(), String> {
    r.string()?; // hash
    r.blob()?; // 图像字节
    Ok(())
}

// ---------------- 模型本体 ----------------

#[derive(Default)]
struct Bone {
    name: String,
    parent: String,
    cubes: Vec<Vec<Face>>,
    pivot: V3,
    rotation: V3,
}

#[derive(Default)]
struct Model {
    identifier: String,
    tex_w: f32,
    tex_h: f32,
    vb_w: f32,
    vb_h: f32,
    vb_off: Vec<f32>,
    bones: Vec<Bone>,
}

fn parse_model(r: &mut R, format: u32) -> Result<Model, String> {
    if format > 15 {
        r.string()?; // sha256
    }
    let mut m = Model::default();
    let bone_count = r.varint()?;
    for _ in 0..bone_count {
        let mut bone = Bone::default();
        bone.parent = r.string()?;
        let cube_count = r.varint()?;
        for _ in 0..cube_count {
            let face_count = r.varint()?;
            let mut faces = Vec::with_capacity(face_count as usize);
            for _ in 0..face_count {
                let mut f = Face::default();
                f.normal = r.v3()?;
                for i in 0..4 {
                    f.verts[i].p = r.v3()?;
                    f.verts[i].u = r.f32()?;
                    f.verts[i].v = r.f32()?;
                }
                faces.push(f);
            }
            for _ in 0..3 {
                r.varint()?; // zeroSize[3]
            }
            bone.cubes.push(faces);
        }
        bone.name = r.string()?;
        // dontRender / hidden / cubesHidden / hideChildren / reset
        for _ in 0..5 {
            r.varint()?;
        }
        bone.pivot = r.v3()?;
        bone.rotation = r.v3()?;
        m.bones.push(bone);
    }

    m.identifier = r.string()?;
    m.tex_h = r.f32()?;
    m.tex_w = r.f32()?;
    m.vb_h = r.f32()?;
    m.vb_w = r.f32()?;
    let off_n = r.varint()?;
    for _ in 0..off_n {
        m.vb_off.push(r.f32()?);
    }
    r.f32()?; // scaleX
    r.f32()?; // scaleY

    if r.varint()? > 0 {
        // 旧版 info.json：name/tips/额外动画/作者/license/free
        r.string()?;
        r.string()?;
        let n = r.varint()?;
        for _ in 0..n {
            r.string()?;
        }
        let n = r.varint()?;
        for _ in 0..n {
            r.string()?;
        }
        r.string()?;
        r.varint()?;
    }

    let n = r.varint()?;
    for _ in 0..n {
        r.string()?;
        r.string()?;
    }
    let n = r.varint()?;
    for _ in 0..n {
        r.string()?;
    }
    let n = r.varint()?;
    for _ in 0..n {
        r.string()?;
    }

    Ok(m)
}

// ---------------- JSON 输出 ----------------

fn num(v: f32) -> String {
    let v = clean_num(v);
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        let s = format!("{:.5}", v);
        let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        if s.is_empty() || s == "-0" {
            "0".to_string()
        } else {
            s
        }
    }
}

fn vec3_json(v: V3) -> String {
    format!("[{},{},{}]", num(v.x), num(v.y), num(v.z))
}

fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 把解析出的模型写成 Bedrock 几何 JSON（结构与 C++ 版一致）。
fn model_to_json(m: &Model) -> String {
    let tex_w = m.tex_w as i32;
    let tex_h = m.tex_h as i32;
    let mut bones = Vec::new();
    for b in &m.bones {
        let mut s = String::from("{");
        s.push_str(&format!("\"name\":{}", json_str(&b.name)));
        s.push_str(&format!(",\"pivot\":{}", vec3_json(V3::new(-b.pivot.x, b.pivot.y, b.pivot.z))));
        if !b.parent.is_empty() {
            s.push_str(&format!(",\"parent\":{}", json_str(&b.parent)));
        }
        let d = 180.0f32 / std::f32::consts::PI;
        let rot = V3::new(-b.rotation.x * d, -b.rotation.y * d, b.rotation.z * d);
        if rot.x.abs() > 1e-6 || rot.y.abs() > 1e-6 || rot.z.abs() > 1e-6 {
            s.push_str(&format!(",\"rotation\":{}", vec3_json(rot)));
        }
        let mut cubes = Vec::new();
        for faces in &b.cubes {
            let c = restore_cube(faces, 0.0, tex_w, tex_h);
            let mut cs = String::from("{");
            cs.push_str(&format!("\"origin\":{}", vec3_json(c.origin)));
            cs.push_str(&format!(",\"size\":{}", vec3_json(c.size)));
            cs.push_str(&format!(",\"pivot\":{}", vec3_json(c.pivot)));
            cs.push_str(&format!(",\"rotation\":{}", vec3_json(c.rotation)));
            cs.push_str(",\"uv\":{");
            let mut first = true;
            for (name, box_) in &c.uv {
                if !first {
                    cs.push(',');
                }
                first = false;
                cs.push_str(&format!(
                    "{}:{{\"uv\":[{},{}],\"uv_size\":[{},{}]}}",
                    json_str(name),
                    num(box_.u),
                    num(box_.v),
                    num(box_.u_size),
                    num(box_.v_size)
                ));
            }
            cs.push_str("}}");
            cubes.push(cs);
        }
        if !cubes.is_empty() {
            s.push_str(&format!(",\"cubes\":[{}]", cubes.join(",")));
        }
        s.push('}');
        bones.push(s);
    }

    let mut off = Vec::new();
    for v in &m.vb_off {
        off.push(num(*v));
    }

    format!(
        "{{\"format_version\":\"1.12.0\",\"minecraft:geometry\":[{{\"description\":{{\"identifier\":{},\"texture_width\":{},\"texture_height\":{},\"visible_bounds_width\":{},\"visible_bounds_height\":{},\"visible_bounds_offset\":[{}]}},\"bones\":[{}]}}]}}",
        json_str(&m.identifier),
        num(m.tex_w),
        num(m.tex_h),
        num(m.vb_w),
        num(m.vb_h),
        off.join(","),
        bones.join(",")
    )
}


// ---------------- 动画 ----------------

#[derive(Clone)]
enum Molang {
    Num(f32),
    Str(String),
}

#[derive(Clone, Default)]
struct MolangPair([Option<Molang>; 3]);

#[derive(Clone)]
struct Keyframe {
    post: MolangPair,
    pre: Option<MolangPair>,
    lerp: u8, // 0=linear 1=step 2=catmullrom
}

pub struct Anim {
    pub name: String,
    pub json: String,
}

fn read_molang(r: &mut R) -> Result<Molang, String> {
    match r.byte()? {
        1 => Ok(Molang::Num(r.f32()?)),
        2 => Ok(Molang::Str(r.string()?)),
        t => Err(format!("未知关键帧类型 {t}")),
    }
}

fn read_molang_pair(r: &mut R) -> Result<MolangPair, String> {
    let mut p = MolangPair::default();
    for i in 0..3 {
        p.0[i] = Some(read_molang(r)?);
    }
    Ok(p)
}

fn molang_json(m: &Option<Molang>) -> String {
    match m {
        Some(Molang::Num(v)) => {
            if v.abs() < 1e-6 {
                "0".to_string()
            } else {
                format!("{}", v)
            }
        }
        Some(Molang::Str(s)) => json_str(s),
        None => "null".to_string(),
    }
}

fn pair_json(p: &MolangPair) -> String {
    let same = match (&p.0[0], &p.0[1], &p.0[2]) {
        (Some(Molang::Num(a)), Some(Molang::Num(b)), Some(Molang::Num(c))) => {
            (a - b).abs() < 1e-6 && (b - c).abs() < 1e-6
        }
        (Some(Molang::Str(a)), Some(Molang::Str(b)), Some(Molang::Str(c))) => a == b && b == c,
        _ => false,
    };
    if same {
        return molang_json(&p.0[0]);
    }
    format!("[{},{},{}]", molang_json(&p.0[0]), molang_json(&p.0[1]), molang_json(&p.0[2]))
}

/// 关键帧时间：0 写成 "0.0"，否则定点 6 位再去零（对应 formatFixedTrimmed）。
fn time_key(t: f32) -> String {
    if t.abs() < 1e-6 {
        return "0.0".to_string();
    }
    let mut s = format!("{:.6}", t);
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.push('0');
    }
    s
}

/// 时间轴 / 音效的时间键（对应 formatGeneral：6 位有效数字，如 0.29 而不是 0.29000002）。
fn general_key(t: f32) -> String {
    let v = t as f64;
    if v == 0.0 {
        return "0".to_string();
    }
    let sign = if v < 0.0 { "-" } else { "" };
    let v = v.abs();
    // 6 位有效数字的科学计数法，再还原成一般写法
    let sci = format!("{:.5e}", v);
    let (mant, exp) = sci.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0').to_string();
    let digits = if digits.is_empty() { "0".to_string() } else { digits };
    if exp < -4 || exp >= 6 {
        let mut m = digits[..1].to_string();
        if digits.len() > 1 {
            m.push('.');
            m.push_str(&digits[1..]);
        }
        return format!("{}{}e{}{:02}", sign, m, if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    if exp >= 0 {
        let ip = exp as usize + 1;
        if digits.len() <= ip {
            format!("{}{}{}", sign, digits, "0".repeat(ip - digits.len()))
        } else {
            format!("{}{}.{}", sign, &digits[..ip], &digits[ip..])
        }
    } else {
        format!("{}0.{}{}", sign, "0".repeat((-exp - 1) as usize), digits)
    }
}

struct Channel {
    kfs: Vec<(f32, Keyframe)>,
}

fn parse_channel(r: &mut R) -> Result<Option<Channel>, String> {
    let n = r.varint()?;
    if n == 0 {
        return Ok(None);
    }
    let mut kfs = Vec::with_capacity(n as usize);
    for _ in 0..n {
        let t = r.f32()? / 20.0;
        let lerp = r.varint()? as u8;
        let first = read_molang_pair(r)?;
        let has_pre = r.varint()?;
        if has_pre >= 2 {
            return Err("关键帧 pre 标志异常".into());
        }
        let (post, pre) = if has_pre != 0 {
            let second = read_molang_pair(r)?;
            (second, Some(first))
        } else {
            (first, None)
        };
        kfs.push((t, Keyframe { post, pre, lerp }));
    }
    Ok(Some(Channel { kfs }))
}

fn channel_json(c: &Option<Channel>) -> Option<String> {
    let c = c.as_ref()?;
    if c.kfs.is_empty() {
        return None;
    }
    if c.kfs.len() == 1 {
        let (t, kf) = &c.kfs[0];
        if t.abs() < 1e-6 && kf.pre.is_none() && kf.lerp == 0 {
            return Some(pair_json(&kf.post));
        }
    }
    let mut parts: Vec<String> = Vec::new();
    for (t, kf) in &c.kfs {
        let key = time_key(*t);
        let val = if kf.pre.is_none() && kf.lerp == 0 {
            pair_json(&kf.post)
        } else {
            let mut s = String::from("{");
            s.push_str(&format!("\"post\":{}", pair_json(&kf.post)));
            if let Some(pre) = &kf.pre {
                s.push_str(&format!(",\"pre\":{}", pair_json(pre)));
            }
            if kf.lerp == 1 {
                s.push_str(",\"lerp_mode\":\"step\"");
            } else if kf.lerp == 2 {
                s.push_str(",\"lerp_mode\":\"catmullrom\"");
            }
            s.push('}');
            s
        };
        if let Some(last) = parts.last() {
            if last.starts_with(&format!("\"{}\":", key)) {
                parts.pop();
            }
        }
        parts.push(format!("\"{}\":{}", key, val));
    }
    Some(format!("{{{}}}", parts.join(",")))
}

fn parse_timeline(r: &mut R) -> Result<Vec<(f32, Vec<String>)>, String> {
    let n = r.varint()?;
    let mut out = Vec::new();
    for _ in 0..n {
        let inside = r.varint()?;
        let mut ev = Vec::new();
        for _ in 0..inside {
            ev.push(r.string()?);
        }
        let t = r.f32()? / 20.0;
        out.push((t, ev));
    }
    Ok(out)
}

fn parse_effects(r: &mut R) -> Result<Vec<(f32, String)>, String> {
    let n = r.varint()?;
    let mut out = Vec::new();
    for _ in 0..n {
        let name = r.string()?;
        let t = r.f32()? / 20.0;
        out.push((t, name));
    }
    Ok(out)
}

/// 解析一段动画数据，产出与 C++ 版结构一致的 JSON 与里面的剪辑名。
fn parse_animations(r: &mut R, format: u32, file_name: &str) -> Result<Anim, String> {
    if format > 15 {
        r.string()?; // hash
    }
    let count = r.varint()?;
    let mut clips: Vec<String> = Vec::new();

    for _ in 0..count {
        let mut obj = String::from("{");
        let mut first = true;
        let push = |s: String, obj: &mut String, first: &mut bool| {
            if !*first {
                obj.push(',');
            }
            *first = false;
            obj.push_str(&s);
        };

        let name = r.string()?;
        let len = r.f32()? / 20.0;
        if len > 0.0 && len.is_finite() {
            push(format!("\"animation_length\":{}", num(len)), &mut obj, &mut first);
        }
        let loop_mode = r.varint()?;
        if loop_mode == 1 {
            push("\"loop\":true".to_string(), &mut obj, &mut first);
        } else if loop_mode == 3 {
            push("\"loop\":\"hold_on_last_frame\"".to_string(), &mut obj, &mut first);
        }

        if format > 9 {
            for key in ["start_delay", "loop_delay", "blend_weight"] {
                if r.varint()? != 0 {
                    match r.varint()? {
                        1 => push(format!("\"{key}\":{}", num(r.f32()?)), &mut obj, &mut first),
                        2 => push(format!("\"{key}\":{}", json_str(&r.string()?)), &mut obj, &mut first),
                        t => return Err(format!("未知 molang 类型 {t}")),
                    }
                }
            }
            if r.varint()? != 0 {
                let v = r.varint()? != 0;
                push(format!("\"override_previous_animation\":{v}"), &mut obj, &mut first);
            }
        }

        let bone_count = r.varint()?;
        let mut bones: Vec<String> = Vec::new();
        for _ in 0..bone_count {
            let bone_name = r.string()?;
            let rotation = parse_channel(r)?;
            let position = parse_channel(r)?;
            let scale = parse_channel(r)?;
            let mut b = String::new();
            let mut b_first = true;
            for (key, ch) in [("rotation", &rotation), ("position", &position), ("scale", &scale)] {
                if let Some(j) = channel_json(ch) {
                    if !b_first {
                        b.push(',');
                    }
                    b_first = false;
                    b.push_str(&format!("\"{key}\":{j}"));
                }
            }
            if !b.is_empty() {
                bones.push(format!("{}:{{{}}}", json_str(&bone_name), b));
            }
        }
        if !bones.is_empty() {
            push(format!("\"bones\":{{{}}}", bones.join(",")), &mut obj, &mut first);
        }

        let tl = parse_timeline(r)?;
        if !tl.is_empty() {
            let mut parts = Vec::new();
            for (t, evs) in &tl {
                let arr: Vec<String> = evs.iter().map(|e| json_str(e)).collect();
                parts.push(format!("\"{}\":[{}]", general_key(*t), arr.join(",")));
            }
            push(format!("\"timeline\":{{{}}}", parts.join(",")), &mut obj, &mut first);
        }

        if format > 9 {
            let eff = parse_effects(r)?;
            if !eff.is_empty() {
                let mut parts = Vec::new();
                for (t, name) in &eff {
                    let key = if t.abs() < 1e-6 { "0.0".to_string() } else { general_key(*t) };
                    parts.push(format!("\"{}\":{{\"effect\":{}}}", key, json_str(name)));
                }
                push(format!("\"sound_effects\":{{{}}}", parts.join(",")), &mut obj, &mut first);
            }
        }

        obj.push('}');
        clips.push(format!("{}:{}", json_str(&name), obj));
    }

    let mut root = String::from("{\"format_version\":\"1.8.0\"");
    if !clips.is_empty() {
        root.push_str(&format!(",\"animations\":{{{}}}", clips.join(",")));
    }
    root.push('}');

    Ok(Anim { name: file_name.to_string(), json: root })
}

/// 动画文件命名的 modelId 映射（与 C++ GetAnimationModelName 一致）。
/// 老版本的动画文件命名（与 GetAnimationModelName(id,false) 一致，11/13 号不同）。
fn model_name_old(id: u64) -> String {
    const NAMES: [&str; 14] = [
        "unknown", "main", "arm", "extra", "tac", "arrow", "carryon", "parcool", "swem",
        "slashblade", "tlm", "fp_arm", "immersive_melodies", "irons_spell_books",
    ];
    if id > 0 && (id as usize) < NAMES.len() {
        NAMES[id as usize].to_string()
    } else {
        format!("unk_{id}")
    }
}

fn model_name(id: u64) -> String {
    const NAMES: [&str; 14] = [
        "unknown", "main", "arm", "extra", "tac", "arrow", "carryon", "parcool", "swem",
        "slashblade", "tlm", "fp.arm", "immersive_melodies", "iss",
    ];
    if id > 0 && (id as usize) < NAMES.len() {
        NAMES[id as usize].to_string()
    } else {
        format!("unk_{id}")
    }
}

// ---------------- 顶层遍历 ----------------

/// 解析出的一个几何模型。
pub struct Geom {
    pub name: String,
    pub json: String,
}

/// 解析出的一张贴图（v3 里通常是已编码的 PNG/WebP 字节）。
pub struct Texture {
    pub name: String,
    pub data: Vec<u8>,
    pub format: u64,
}

/// 从解密后的 V3 模型流里取出所有几何模型（跳过音效/函数/语言/动画/控制器/贴图）。
pub fn geometries(payload: &V3Payload) -> Result<Vec<Geom>, String> {
    Ok(analyze(payload)?.0)
}

type Parsed = (Vec<Geom>, Vec<Texture>, Vec<Anim>);

/// 同时取出几何、贴图与动画。按流内版本分三条布局：<4、4..15、>=16。
pub fn analyze(payload: &V3Payload) -> Result<Parsed, String> {
    let format = payload.header.format;
    let mut r = R::new(&payload.decompressed);
    let ver = r.u32()?;
    if ver != format {
        return Err(format!("流内版本 {ver} 与头里的 {format} 不一致"));
    }
    let mut geoms = Vec::new();
    let mut textures = Vec::new();
    let mut anims = Vec::new();
    if format < 4 {
        legacy_v1(&mut r, format, &mut geoms, &mut textures, &mut anims)?;
    } else if format <= 15 {
        legacy_v15(&mut r, format, &mut geoms, &mut textures, &mut anims)?;
    } else {
        modern(&mut r, format, &mut geoms, &mut textures, &mut anims)?;
    }
    Ok((geoms, textures, anims))
}

/// 老格式（format<4）：无音效/函数/语言/子实体/控制器，贴图是裸 RGBA。
fn legacy_v1(
    r: &mut R,
    format: u32,
    geoms: &mut Vec<Geom>,
    textures: &mut Vec<Texture>,
    anims: &mut Vec<Anim>,
) -> Result<(), String> {
    let n = r.varint()?;
    for _ in 0..n {
        r.varint()?;
    }
    let n = r.varint()?;
    for _ in 0..n {
        let id = r.varint()?;
        if r.varint()? == 0 {
            continue;
        }
        let model = parse_model(r, format)?;
        let name = legacy_model_name(id)?;
        if !model.bones.is_empty() {
            geoms.push(Geom { name, json: model_to_json(&model) });
        }
    }
    let n = r.varint()?;
    for _ in 0..n {
        let id = r.varint()?;
        if r.varint()? == 0 {
            continue;
        }
        let a = parse_animations(r, format, &model_name_old(id))?;
        anims.push(a);
    }
    let n = r.varint()?;
    for _ in 0..n {
        let mut name = r.string()?;
        if name == "/ARROW\\" {
            name = "arrow".into();
        }
        if r.varint()? != 1 {
            return Err("老格式贴图标记位不是 1".into());
        }
        let data = r.vec_blob()?;
        let w = r.varint()? as u32;
        let h = r.varint()? as u32;
        if let Some(png) = crate::img::rgba_to_png(&data, w, h) {
            textures.push(Texture { name, data: png, format: 2 });
        }
    }
    // 剩下三张 hash 表：模型(id+hash) / 动画(id+hash) / 贴图(name+hash)
    for has_id in [true, true, false] {
        let n = r.varint()?;
        for _ in 0..n {
            if has_id {
                r.varint()?;
            }
            r.string()?;
        }
    }
    Ok(())
}

/// 老格式（4..15）：贴图仍是裸 RGBA，多了控制器/音效/头像表。
fn legacy_v15(
    r: &mut R,
    format: u32,
    geoms: &mut Vec<Geom>,
    textures: &mut Vec<Texture>,
    anims: &mut Vec<Anim>,
) -> Result<(), String> {
    let n = r.varint()?;
    for _ in 0..n {
        r.varint()?;
    }
    let n = r.varint()?;
    for _ in 0..n {
        let id = r.varint()?;
        if r.varint()? == 0 {
            continue;
        }
        let model = parse_model(r, format)?;
        let name = legacy_model_name(id)?;
        if !model.bones.is_empty() {
            geoms.push(Geom { name, json: model_to_json(&model) });
        }
    }
    let n = r.varint()?;
    for _ in 0..n {
        let id = r.varint()?;
        if r.varint()? == 0 {
            continue;
        }
        let a = parse_animations(r, format, &model_name_old(id))?;
        anims.push(a);
    }
    if format > 9 {
        let n = r.varint()?;
        for _ in 0..n {
            if r.varint()? == 0 {
                continue;
            }
            skip_controllers(r, format)?;
        }
        let n = r.varint()?;
        for _ in 0..n {
            r.string()?;
            r.string()?;
        }
    }
    let n = r.varint()?;
    for _ in 0..n {
        let mut name = r.string()?;
        if name == "/ARROW\\" {
            name = "arrow".into();
        }
        let data = r.vec_blob()?;
        let w = r.varint()? as u32;
        let h = r.varint()? as u32;
        if let Some(png) = crate::img::rgba_to_png(&data, w, h) {
            textures.push(Texture { name, data: png, format: 2 });
        }
        let subs = r.varint()?;
        for _ in 0..subs {
            r.varint()?; // specular type
            r.blob()?;
            r.varint()?;
            r.varint()?;
        }
    }
    if format > 9 {
        let n = r.varint()?;
        for _ in 0..n {
            r.string()?;
            r.blob()?;
        }
        let n = r.varint()?;
        for _ in 0..n {
            r.string()?;
            r.string()?;
        }
    }
    let n = r.varint()?; // 头像贴图
    for _ in 0..n {
        r.string()?;
        r.blob()?;
        r.varint()?;
        r.varint()?;
    }
    let n = r.varint()?;
    for _ in 0..n {
        r.varint()?;
        r.string()?;
    }
    let n = r.varint()?;
    for _ in 0..n {
        r.varint()?;
        r.string()?;
    }
    let n = r.varint()?;
    for _ in 0..n {
        r.string()?;
        r.string()?;
        let subs = r.varint()?;
        for _ in 0..subs {
            r.varint()?;
            r.string()?;
        }
    }
    Ok(())
}

fn legacy_model_name(id: u64) -> Result<String, String> {
    match id {
        1 => Ok("main".into()),
        2 => Ok("arm".into()),
        3 => Ok("arrow".into()),
        _ => Err(format!("老格式出现未知模型 id {id}")),
    }
}

/// 现代格式（>=16）的遍历主体。
fn modern(
    r: &mut R,
    format: u32,
    out: &mut Vec<Geom>,
    textures: &mut Vec<Texture>,
    anims: &mut Vec<Anim>,
) -> Result<(), String> {
    let mut r = r;

    // 音效
    let n = r.varint()?;
    for _ in 0..n {
        r.string()?;
        r.string()?;
        r.blob()?;
    }
    // 函数
    let n = r.varint()?;
    for _ in 0..n {
        r.string()?;
        r.string()?;
        r.blob()?;
    }
    // 语言
    let n = r.varint()?;
    for _ in 0..n {
        r.string()?;
        r.string()?;
        let k = r.varint()?;
        for _ in 0..k {
            r.string()?;
            r.string()?;
        }
    }

    let mut parse_sub_entity = |r: &mut R, category: &str| -> Result<(), String> {
        if format <= 26 {
            r.string()?;
        }
        let sub_anim = if r.varint()? != 0 {
            Some(parse_animations(r, format, category)?)
        } else {
            None
        };
        if r.varint()? != 0 {
            r.string()?; // 控制器 hash
            skip_controllers(r, format)?;
        }
        skip_image(r)?; // 基础 UV 贴图
        for _ in 0..4 {
            r.varint()?; // uv w/h/format/frames
        }
        let n = r.varint()?;
        for _ in 0..n {
            r.varint()?; // specular type
            skip_image(r)?;
            for _ in 0..4 {
                r.varint()?;
            }
        }
        let model = parse_model(r, format)?;
        let mut names: Vec<String> = Vec::new();
        if format > 26 {
            let subs = r.varint()?;
            for _ in 0..subs {
                let mut name = r.string()?;
                if let Some(i) = name.find(':') {
                    if name.contains("minecraft:") {
                        name = name[i + 1..].to_string();
                    }
                }
                names.push(name);
            }
        }
        let json = if model.bones.is_empty() { None } else { Some(model_to_json(&model)) };
        if let Some(json) = json {
            for name in &names {
                out.push(Geom { name: format!("{category}/{name}"), json: json.clone() });
            }
        }
        if let Some(a) = sub_anim {
            for name in &names {
                anims.push(Anim { name: format!("{category}/{name}"), json: a.json.clone() });
            }
        }
        Ok(())
    };

    if format < 26 {
        let n = r.varint()?;
        for _ in 0..n {
            parse_sub_entity(&mut r, "SubEntity")?;
        }
        r.varint()?;
    } else {
        let n = r.varint()?;
        for _ in 0..n {
            parse_sub_entity(&mut r, "vehicle")?;
        }
        let n = r.varint()?;
        for _ in 0..n {
            parse_sub_entity(&mut r, "projectiles")?;
        }
    }

    // 现代格式里玩家模型在尾部：动画 -> 控制器 -> 贴图 -> 模型(1=main, 2=arm)
    let early = r.varint()?;
    if early == 0 {
        return Err("这是仅含子实体的文件，没有玩家模型".into());
    }

    let n = r.varint()?;
    for _ in 0..n {
        let model_id = r.varint()?;
        let name = model_name(model_id);
        let a = parse_animations(&mut r, format, &name)?;
        anims.push(a);
    }

    let n = r.varint()?;
    for _ in 0..n {
        r.string()?; // 控制器名
        r.string()?; // hash
        skip_controllers(&mut r, format)?;
    }

    // 贴图
    let n = r.varint()?;
    for _ in 0..n {
        let name = r.string()?;
        r.string()?; // hash
        let data = r.vec_blob()?;
        r.varint()?; // width
        r.varint()?; // height
        let fmt = r.varint()?;
        r.varint()?; // frames
        if let Some(png) = crate::img::to_png(&data, fmt) {
            textures.push(Texture { name, data: png, format: 2 });
        } else {
            textures.push(Texture { name, data, format: fmt });
        }
        let subs = r.varint()?;
        for _ in 0..subs {
            r.varint()?;
            skip_image(&mut r)?;
            for _ in 0..4 {
                r.varint()?;
            }
        }
    }

    let n = r.varint()?;
    for _ in 0..n {
        let model_id = r.varint()?;
        let model = parse_model(&mut r, format)?;
        let name = match model_id {
            1 => "main",
            2 => "arm",
            other => return Err(format!("未知玩家模型 id {other}")),
        };
        if !model.bones.is_empty() {
            out.push(Geom { name: name.to_string(), json: model_to_json(&model) });
        }
    }

    Ok(())
}
