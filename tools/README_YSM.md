# YSM 模型本地导入（解密 → 女仆皮肤）

把 Yes Steve Model 的加密 `.ysm`（以及 `.mxc`、压缩包、模型文件夹）在本机解密，装成车万女仆 NCLR 版能直接用的皮肤。

```
.ysm  --YSMParser 解密-->  工程目录  --ysm_import.py-->  skins/<id>.json + <id>.png + <id>.animation.json
```

模组侧不用改：它会自动扫描配置目录里的 `skins/*.json` + 同名 `*.png`，把它们加进模型列表。

## 1. 准备解密核心

需要一个 `YSMParser` 可执行文件（MIT 协议的开源解密器，覆盖 V1 / V2 / V3 全部加密格式）：

- 直接下载现成版本：`https://github.com/OpenYSM/YSMParser/releases`，取对应系统的压缩包，得到 `YSMParser.exe`（Windows）。
- 或者自己编译：`cmake -S . -B build -DCMAKE_BUILD_TYPE=Release && cmake --build build -j`。

放到 `tools/bin/YSMParser.exe`（Windows）或 `tools/bin/YSMParser`（Linux/macOS），也可以用 `--parser` 指定路径，或设环境变量 `YSM_PARSER`。

本机已用这套流程做过 V3 打包 → 解密 → 导入的往返测试。

## 2. 导入模型

```powershell
# 单个文件，装进游戏（把 D:/NCLR 换成你的游戏根目录）
python tools/ysm_import.py "D:\下载\灵梦.ysm" --game-dir "D:/NCLR" --name reimu

# 一整个文件夹里的所有 .ysm
python tools/ysm_import.py "D:\下载\ysm模型" --game-dir "D:/NCLR"

# 只输出到指定目录，自己再拷
python tools/ysm_import.py 灵梦.ysm -o .\skins --name reimu --label "博丽灵梦"
```

- `--name` 皮肤 id，只能是小写字母 / 数字 / `_` / `-`，最长 40；不写就按文件名生成（纯中文名会退化成 `ysm_model` 这类安全 id）。
- `--label` 显示名，默认取模型自带的 `metadata.name`。
- 游戏内路径固定为 `<游戏根目录>/horizon-mod-data/touhou_little_maid/skins/`。

## 3. 游戏里怎么用

打开女仆管理界面 → 中栏底部的模型按钮 → 列表里点一下即可切换；`默认酒狐` 是原版模型，切回它即可还原。

或者用「模型切换器」物品：右击女仆切下一个模型，潜行右击切上一个。

## 4. 打进 hmod（内置模型，随包分发）

```powershell
python tools/ysm_import.py 灵梦.ysm --pack . --name reimu
```

会在 `assets/touhou_little_maid/ysm/` 写 `reimu.json` / `reimu.png` / `reimu.animation.json`，并把条目追加进 `assets/touhou_little_maid/ysm/catalog.json`；之后照常 `bash build.sh` 重新打包即可。

## 5. 已知限制

| 限制 | 说明 |
|---|---|
| 单几何体 | 一个模型只能有 1 个 `minecraft:geometry`；`main` + `arm` 会优先取 `main` |
| 贴图 | 只读 PNG，边长 ≤ 1024；`webp` 会在导入时提示，需要先转成 PNG |
| 骨骼/面数 | 最多 255 根骨骼、8192 个面（模组渲染上限） |
| 动画 | 只认名字里带 `idle/stand`、`walk`、`sit`、`hurt/damage`、`die/death` 的动画，其余（攻击、游泳等）不生效 |
| 皮肤数量 | 模型列表最多 17 项 |
| 名字 | 中文文件名会退化成安全 id，建议直接用 `--name` 指定拼音 id，`--label` 写中文显示名 |

## 6. 排错

- **提示找不到 YSMParser**：确认可执行文件在 `tools/bin/` 下，或显式 `--parser`。
- **解密失败 / 0 字节**：文件可能是 `.mxc` 新格式或被截断，换最新版 YSMParser 再试。
- **进游戏看不到模型**：检查 `skins/<id>.json` 与 `<id>.png` 是否同名成对存在；几何里 `texture_width/height` 要为数字。
- **模型显示成原版**：说明几何解析被回退（骨骼层级/几何不合规），把该 `.ysm` 发我，我按它做兼容。
