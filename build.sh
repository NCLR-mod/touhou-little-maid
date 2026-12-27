#!/usr/bin/env bash
# 构建：源码 -> cargo-horizon-mod -> realign_std -> 自校验 -> 同步 sha512
# SDK：sdk2/horizon（带 mod_abi 补丁，含 free_dynamic_texture / kept_model / PartOverride 等新 API）
# 标准库：NCLR 2.0.6 IPA 内的 horizon-wasm-std-1.99.1.wasm（sha256 c1d04e08…）
set -euo pipefail
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MOD_ID="touhou_little_maid"
OUT="$SRC/$MOD_ID.hmod"

SDK_ROOT="${SDK_ROOT:-/home/user/Doubao/chats/38457306144666114}"
TREE="$SDK_ROOT/sdk2/horizon"
CARGO_HORIZON="$TREE/target/fast/cargo-horizon-mod"
STD_WASM="${STD_WASM:-$SDK_ROOT/nclr-repo/ios/wasm-std/horizon-wasm-std-1.99.1.wasm}"

for f in "$CARGO_HORIZON" "$STD_WASM"; do
  [[ -e "$f" ]] || { echo "error: 缺少 $f" >&2; exit 1; }
done

S="$TREE/target/mod-build/standalone/$MOD_ID"
mkdir -p "$S/src"
rm -f "$S/src"/*.rs
rm -rf "$S/src"; cp -r "$SRC/src" "$S/src"
cp "$SRC/horizon-mod.toml" "$S/"
cp "$SRC/Cargo.toml" "$S/Cargo.toml"
[[ -f "$SRC/Cargo.lock" ]] && cp "$SRC/Cargo.lock" "$S/Cargo.lock" || true
sed -i 's#path = ".*"#path = "../../../../crates/horizon-mod-api"#' "$S/Cargo.toml"
[[ -f "$SRC/icon.png" ]] && cp "$SRC/icon.png" "$S/icon.png"
rm -rf "$S/assets" "$S/data"
for d in assets data; do
  [[ -d "$SRC/$d" ]] && cp -r "$SRC/$d" "$S/"
done

export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-1.99.1-x86_64-unknown-linux-gnu}"
export PATH="$HOME/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu/bin:$HOME/.cargo/bin:$PATH"
cd "$S"
"$CARGO_HORIZON" build --wasm

python3 "$SRC/tools/realign_std.py" "$S/target/horizon-mod/$MOD_ID.hmod" "$OUT" --std "$STD_WASM"

# 自校验：env 导入全部由 std 覆盖 + horizon_mod_abi 导出存在 + manifest sha512 一致。
python3 - "$OUT" "$STD_WASM" "$SRC/tools" <<'PY'
import sys, zipfile, hashlib, tomllib
sys.path.insert(0, sys.argv[3])
import realign_std as R
hmod, std = sys.argv[1], sys.argv[2]
z = zipfile.ZipFile(hmod)
wasm = z.read("mod.wasm")
ex = R.exports(open(std, "rb").read())
imps = [f for m, f in R.imports(wasm) if m == "env" and f not in R.IGNORED]
missing = [f for f in imps if f not in ex]
assert not missing, "未解析导入: %s" % missing[:5]
assert "horizon_mod_abi" in R.exports(wasm), "缺少 horizon_mod_abi 导出"
man = tomllib.loads(z.read("horizon-mod.toml").decode())
sha = hashlib.sha512(wasm).hexdigest()
assert man["wasm"]["sha512"] == sha, "manifest sha512 与 wasm 不一致"
print("verify ok: env imports %d resolved, sha512 %s" % (len(imps), sha))
PY

python3 - "$SRC/horizon-mod.toml" "$OUT" <<'PY'
import hashlib, re, sys, zipfile
manifest_path, hmod_path = sys.argv[1], sys.argv[2]
wasm = zipfile.ZipFile(hmod_path).read("mod.wasm")
sha = hashlib.sha512(wasm).hexdigest()
s = open(manifest_path, encoding="utf-8-sig").read()
s = re.sub(r'sha512\s*=\s*"[0-9a-fA-F]{128}"', 'sha512 = "%s"' % sha, s)
open(manifest_path, "w", encoding="utf-8-sig").write(s)
print("synced horizon-mod.toml sha512:", sha)
PY

echo "ok: $OUT"

# 每次编完自动跑交付前自检（踩过的坑逐条查）
bash "$SRC/tools/selfcheck.sh" || { echo "自检没过，先别交付"; exit 1; }
