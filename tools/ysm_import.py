#!/usr/bin/env python3
"""把 .ysm 模型解密并安装成车万女仆（NCLR）可用的皮肤。

流程：.ysm --(YSMParser 解密)--> 工程目录 --(本脚本)--> skins/<id>.json + <id>.png + <id>.animation.json

用法示例：
  # 装进游戏配置（默认路径 <游戏目录>/horizon-mod-data/touhou_little_maid/skins）
  python tools/ysm_import.py 我的模型.ysm --game-dir "D:/NCLR"

  # 直接指定输出目录
  python tools/ysm_import.py 模型目录/ -o ./skins --name wine_fox

  # 同时打进模组资源包（assets/touhou_little_maid/ysm/ + catalog.json）
  python tools/ysm_import.py 模型.ysm --pack .

依赖：需要一个 YSMParser 可执行文件（解密核心）。放到 tools/bin/YSMParser.exe，
或用 --parser 指定，或设环境变量 YSM_PARSER。
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

MOD_ID = "touhou_little_maid"
ID_RE = re.compile(r"^[a-z0-9_-]{1,40}$")


def die(msg: str) -> "NoReturn":
    print(f"错误：{msg}", file=sys.stderr)
    raise SystemExit(1)


def find_parser(explicit: str | None) -> str:
    cands = []
    if explicit:
        cands.append(explicit)
    if os.environ.get("YSM_PARSER"):
        cands.append(os.environ["YSM_PARSER"])
    here = os.path.dirname(os.path.abspath(__file__))
    for name in ("YSMParser.exe", "YSMParser"):
        cands.append(os.path.join(here, "bin", name))
        cands.append(os.path.join(here, name))
    for path in cands:
        if path and os.path.isfile(path):
            return path
    for name in ("YSMParser.exe", "YSMParser"):
        found = shutil.which(name)
        if found:
            return found
    die("找不到 YSMParser（解密核心）。请放到 tools/bin/ 或用 --parser 指定。")


def run_parser(parser: str, src: str, outdir: str) -> None:
    """对单个 .ysm 或模型目录解密。"""
    work = tempfile.mkdtemp(prefix="ysm_in_")
    try:
        if os.path.isdir(src):
            dst = os.path.join(work, os.path.basename(src.rstrip("/\\")) or "model")
            shutil.copytree(src, dst)
        else:
            shutil.copy2(src, os.path.join(work, os.path.basename(src)))
        proc = subprocess.run(
            [parser, "-i", work, "-o", outdir, "--threads", "1", "-q"],
            capture_output=True, text=True,
        )
        if proc.returncode != 0:
            die(f"YSMParser 失败：\n{proc.stdout}\n{proc.stderr}")
    finally:
        shutil.rmtree(work, ignore_errors=True)


def project_root(outdir: str) -> str:
    for root, _dirs, files in os.walk(outdir):
        if "ysm.json" in files:
            return root
    # 旧版可能没有 ysm.json，只有裸 models/animation/贴图
    for root, _dirs, files in os.walk(outdir):
        if any(f.endswith(".json") for f in files):
            return root
    die("解密后没有找到工程文件")


def pick(paths: list[str], pred) -> str | None:
    for p in paths:
        if pred(p):
            return p
    return None


def texture_entry(entry) -> str | None:
    if isinstance(entry, str):
        return entry
    if isinstance(entry, dict):
        for key in ("uv", "path", "texture"):
            if isinstance(entry.get(key), str):
                return entry[key]
    return None


def read_project(root: str) -> dict:
    """返回 {'geometry','texture','animation','name'}，缺项为 None。"""
    ysm = None
    ysm_path = os.path.join(root, "ysm.json")
    if os.path.isfile(ysm_path):
        try:
            ysm = json.load(open(ysm_path, encoding="utf-8"))
        except Exception:
            ysm = None
    files: list[str] = []
    for dirpath, _dirs, names in os.walk(root):
        for n in names:
            files.append(os.path.join(dirpath, n))
    rel = lambda p: os.path.relpath(p, root).replace("\\", "/")

    name = None
    geometry = texture = animation = None
    if isinstance(ysm, dict):
        meta = ysm.get("metadata") or {}
        if isinstance(meta.get("name"), str) and meta["name"].strip():
            name = meta["name"].strip()
        player = ((ysm.get("files") or {}).get("player") or {})
        model = player.get("model") or {}
        main = model.get("main") or model.get("default")
        if isinstance(main, str):
            p = os.path.join(root, main)
            if os.path.isfile(p):
                geometry = p
        if geometry is None:
            arm = model.get("arm")
            if isinstance(arm, str) and os.path.isfile(os.path.join(root, arm)):
                geometry = os.path.join(root, arm)
        tex = player.get("texture")
        if isinstance(tex, list):
            for item in tex:
                path = texture_entry(item)
                if path:
                    p = os.path.join(root, path)
                    if os.path.isfile(p):
                        texture = p
                        break
        anims = player.get("animation") or {}
        for key in ("main", "extra", "arm"):
            path = anims.get(key)
            if isinstance(path, str) and os.path.isfile(os.path.join(root, path)):
                animation = os.path.join(root, path)
                break
    if geometry is None:
        geometry = pick(files, lambda p: rel(p) in ("models/main.json", "main.json"))
    if texture is None:
        texture = pick(files, lambda p: p.lower().endswith((".png", ".webp", ".jpg", ".jpeg")))
    if animation is None:
        animation = pick(files, lambda p: "animation" in p.lower() and p.endswith(".json"))
    return {"geometry": geometry, "texture": texture, "animation": animation, "name": name}


def sane_id(text: str | None, fallback: str) -> str:
    base = (text or "").strip().lower()
    base = re.sub(r"[^a-z0-9_-]+", "_", base).strip("_")
    return base[:40] or fallback


def check_geometry(path: str) -> tuple[bool, str]:
    try:
        doc = json.load(open(path, encoding="utf-8"))
    except Exception as exc:
        return False, f"几何不是合法 JSON：{exc}"
    geos = doc.get("minecraft:geometry")
    if not isinstance(geos, list) or not geos:
        return False, "没有 minecraft:geometry"
    if len(geos) != 1:
        return False, f"有 {len(geos)} 个几何体，模组只取单个体"
    desc = geos[0].get("description") or {}
    w = desc.get("texture_width") or 64
    h = desc.get("texture_height") or 64
    if not isinstance(w, (int, float)) or not isinstance(h, (int, float)):
        return False, "texture_width/height 不是数字"
    if not (0 < w <= 1024 and 0 < h <= 1024):
        return False, f"贴图尺寸 {w}x{h} 超出模组上限 1024"
    bones = geos[0].get("bones")
    if not isinstance(bones, list) or not bones:
        return False, "没有骨骼"
    return True, f"{len(bones)} 根骨骼 · 贴图 {int(w)}x{int(h)}"


def install(project: dict, out_dir: str, skin_id: str) -> list[str]:
    geo = project["geometry"]
    if not geo:
        die("解密结果里没有主模型几何")
    ok, why = check_geometry(geo)
    if not ok:
        die(f"几何不可用：{why}")
    os.makedirs(out_dir, exist_ok=True)
    written = []
    dst = os.path.join(out_dir, skin_id + ".json")
    shutil.copy2(geo, dst)
    written.append(dst)
    if project["texture"]:
        ext = os.path.splitext(project["texture"])[1].lower()
        dst = os.path.join(out_dir, skin_id + ".png")
        shutil.copy2(project["texture"], dst)
        written.append(dst + (f"（源文件是 {ext}，模组只读 PNG）" if ext != ".png" else ""))
    if project["animation"]:
        dst = os.path.join(out_dir, skin_id + ".animation.json")
        shutil.copy2(project["animation"], dst)
        written.append(dst)
    return written


def update_catalog(pack_dir: str, skin_id: str, name: str) -> str:
    path = os.path.join(pack_dir, "assets", MOD_ID, "ysm", "catalog.json")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    try:
        entries = json.load(open(path, encoding="utf-8"))
        if not isinstance(entries, list):
            entries = []
    except Exception:
        entries = []
    entries = [e for e in entries if isinstance(e, dict) and e.get("id") != skin_id]
    entries.append({"id": skin_id, "name": name})
    json.dump(entries, open(path, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    return path


def main() -> None:
    ap = argparse.ArgumentParser(description="解密 .ysm 并安装为车万女仆皮肤")
    ap.add_argument("input", help=".ysm 文件、模型目录，或包含多个 .ysm 的目录")
    ap.add_argument("-o", "--out", help="皮肤输出目录（默认按 --game-dir 推算）")
    ap.add_argument("--game-dir", help="游戏根目录，皮肤会写到 <game>/horizon-mod-data/%s/skins" % MOD_ID)
    ap.add_argument("--name", help="皮肤 id（小写字母/数字/_/-，≤40）")
    ap.add_argument("--label", help="显示名（默认取模型自带名字）")
    ap.add_argument("--parser", help="YSMParser 可执行文件路径")
    ap.add_argument("--pack", help="模组工程目录：同时写 assets/%s/ysm/ 与 catalog.json" % MOD_ID)
    ap.add_argument("--keep", help="保留解密中间产物到这个目录")
    args = ap.parse_args()

    if not args.out:
        if not args.game_dir:
            die("请给 -o <皮肤目录> 或 --game-dir <游戏根目录>")
        args.out = os.path.join(args.game_dir, "horizon-mod-data", MOD_ID, "skins")

    parser = find_parser(args.parser)
    jobs: list[str] = []
    if os.path.isdir(args.input):
        for name in sorted(os.listdir(args.input)):
            if name.lower().endswith((".ysm", ".mxc")) or os.path.isdir(os.path.join(args.input, name)):
                jobs.append(os.path.join(args.input, name))
    else:
        jobs.append(args.input)
    if not jobs:
        die("输入里没有 .ysm/.mxc 或模型目录")

    print(f"解密核心：{parser}")
    print(f"输出目录：{args.out}\n")
    done = 0
    failed = 0
    used: set[str] = set()
    for job in jobs:
        stem = os.path.splitext(os.path.basename(job.rstrip("/\\")))[0]
        tmp = tempfile.mkdtemp(prefix="ysm_out_")
        try:
            run_parser(parser, job, tmp)
            root = project_root(tmp)
            project = read_project(root)
            skin_id = sane_id(args.name if len(jobs) == 1 else None, fallback=sane_id(stem, "ysm_model"))
            if not ID_RE.match(skin_id):
                skin_id = sane_id(skin_id, "ysm_model")
            base, n = skin_id, 2
            while skin_id in used:
                skin_id = f"{base[:37]}_{n}"
                n += 1
            used.add(skin_id)
            label = args.label or project["name"] or skin_id
            written = install(project, args.out, skin_id)
            if args.pack:
                written.append(update_catalog(args.pack, skin_id, label))
            if args.keep:
                shutil.copytree(root, os.path.join(args.keep, skin_id), dirs_exist_ok=True)
            print(f"✔ {os.path.basename(job)} → {skin_id}（{label}）")
            for w in written:
                print(f"   {w}")
            done += 1
        except SystemExit:
            failed += 1
            print(f"✘ {os.path.basename(job)} 跳过（原因见上）", file=sys.stderr)
        finally:
            shutil.rmtree(tmp, ignore_errors=True)
    if failed:
        print(f"\n有 {failed} 个文件没导入成功。")
    print(f"\n完成 {done}/{len(jobs)} 个。进游戏后打开女仆管理界面，模型列表里点一下即可切换。")


if __name__ == "__main__":
    main()
