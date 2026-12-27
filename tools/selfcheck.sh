#!/usr/bin/env bash
# 交付前自检：只查“已经踩过的坑”，一条不过就红。
# 用法：bash tools/selfcheck.sh   （build.sh 末尾也会调用）
set -u
cd "$(dirname "$0")/.." || exit 1
fail=0
ok(){ printf '  ok   %s\n' "$1"; }
ng(){ printf '  FAIL %s\n' "$1"; fail=1; }

echo "[1] 版本一致性"
v_src=$(grep -m1 '^version' horizon-mod.toml | sed 's/.*"\(.*\)".*/\1/')
if [ -f touhou_little_maid.hmod ]; then
  v_pkg=$(unzip -p touhou_little_maid.hmod horizon-mod.toml 2>/dev/null | grep -m1 '^version' | sed 's/.*"\(.*\)".*/\1/')
  [ "$v_src" = "$v_pkg" ] && ok "toml=$v_src 包内=$v_pkg" || ng "toml=$v_src 包内=$v_pkg 不一致（没有重新打包？）"
else
  ng "没有 touhou_little_maid.hmod"
fi

echo "[2] 资源路径不得重复拼命名空间（read() 自带 NS: 前缀）"
if grep -rqE 'Identifier::parse_namespaced\(&format!\("\{NS\}:\{NS\}' src/; then
  ng "出现 NS:NS: 双重前缀"
else
  ok "没有双重命名空间"
fi

echo "[3] 静态量必须是 const 可构造的类型（Mutex::new(HashMap::new()) 编译不过）"
if grep -rqE 'Mutex::new\(\s*HashMap::new\(\)\s*\)' src/; then
  ng "静态量里用了非 const 构造的 HashMap::new()"
else
  ok "静态量都是 const 可构造"
fi

echo "[4] 界面按钮一律用原版 widget_button 绘制"
if grep -q 'fn button(' src/maid_screen.rs && grep -q 'widget_button' src/maid_screen.rs; then
  ok "button() 走 widget_button"
else
  ng "找不到 widget_button 封装（别自绘色块当按钮）"
fi

echo "[5] 创意标签引用的物品必须真实存在"
miss=""
for tab in data/touhou_little_maid/horizon/creative_tab/*.json; do
  for it in $(grep -o '"touhou_little_maid:[a-z0-9_]*"' "$tab" | tr -d '"' | sed 's/.*://'); do
    [ -f "data/touhou_little_maid/horizon/item/$it.json" ] || miss="$miss $it"
  done
done
[ -z "$miss" ] && ok "创意标签里的物品都有定义" || ng "缺少物品定义:$miss"

echo "[6] 实体定义必须走 template"
if grep -q '"template"' data/touhou_little_maid/horizon/entity_type/*.json; then
  ok "实体走 template"
else
  ng "实体定义缺 template"
fi

echo "[7] 所有数据/资源 JSON 必须能被解析"
bad=$(find data assets -name '*.json' -print0 | xargs -0 -n1 python3 -c 'import json,sys;json.load(open(sys.argv[1]))' 2>&1 | head -3)
[ -z "$bad" ] && ok "JSON 全部可解析" || ng "JSON 解析失败: $bad"

echo "[8] 包体"
if [ -f touhou_little_maid.hmod ]; then
  sz=$(stat -c%s touhou_little_maid.hmod)
  [ "$sz" -lt 20000000 ] && ok "包体 $((sz/1048576))MB" || ng "包体过大 $sz"
fi

echo "[9] 引擎导入必须全部解析（有未解析就是运行期直接报错）"
log=$(ls -t /tmp/build*.log 2>/dev/null | head -1)
if [ -n "$log" ]; then
  if grep -q 'unresolved: 0' "$log"; then ok "unresolved 0"; else ng "存在未解析导入（看 $log）"; fi
fi

echo
[ $fail -eq 0 ] && echo "SELFCHECK PASS" || echo "SELFCHECK FAIL"
exit $fail
