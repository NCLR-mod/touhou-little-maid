# ysm-rs —— YSMParser 的 Rust 重写（车万女仆 YSM 导入用）

把 OpenYSM/YSMParser（C++，MIT）里「解开 `.ysm` 容器」这部分用纯 Rust 重写，用来替掉原先「Python 脚本 + 外部 YSMParser.exe」的导入链。

## 当前进度

| 版本 | 内容 | 状态 |
| --- | --- | --- |
| V1 | `YSGP`+u32BE 版本号；每文件 AES-128-CBC + zlib | ✅ 完整导出，与 C++ 结果逐字节一致 |
| V2 | 文件名 base64；JavaRandom 派生随机 key 再解 realKey，AES-128-CBC + zlib | ✅ 完整导出，与 C++ 结果逐字节一致 |
| V3 | 文本头 + 尾部 key(32)/iv(24)/CityHash64；魔改 XChaCha20（10/20/30 轮 + 哈希注入 state）→ MT19937-64 异或 → 去 nonce → 魔改 zstd 洗白 → zstd 解压 | ✅ 解出完整二进制模型流，与 C++ `_debug_m_decompressed.bin` 逐字节一致 |
| V3 几何 | 二进制流 → 骨骼 / 方盒（面顶点反推回 Blockbench 方块）/ 逐面 UV → Bedrock `minecraft:geometry` | ✅ 与 C++ 导出 JSON 结构+数值完全一致 |
| V3 贴图 | 现代格式已编码图像（PNG/WebP/JPEG/BMP）→ PNG；老格式裸 RGBA → PNG | ✅ 自动转 PNG，模组可直接用 |
| V3 老格式 | format 1..3（legacy V1）与 4..15（legacy V15）两套布局的几何/动画/贴图 | ✅ 5 个真实模型全部解出 |
| V3 动画 | 关键帧（rotation/position/scale，含 pre/post、lerp_mode、molang float/string）/ timeline / sound_effects → Bedrock `animations` JSON | ✅ 与 C++ 导出语义一致（复杂样本 0 差异） |
| V3 控制器 | 动画状态机 → `animation_controllers` JSON | ⏳ 未做（模组按剪辑名直接播，不需要状态机） |

V3 的模型层：解出来的流是编译后的二进制模型（方块尺寸、旋转、UV 都是压缩过的整数），反推成 `minecraft:geometry` 的 bones/cubes/逐面 UV 后才能给模组直接用。

## 流内版本 → 三种布局

| format | 顶层结构 |
| --- | --- |
| 1..3 | 特性表 → 模型(id 1=main/2=arm/3=arrow) → 动画 → 贴图（裸 RGBA+宽高）→ 模型/动画/贴图三张 hash 表 |
| 4..15 | 同上，但 >9 时多控制器段与音效段；贴图每张还带一层子贴图表；另有头像表 |
| 16..25 | 音效 → 函数 → 语言 → 单一 SubEntity 列表 → 动画(无 hash) → 控制器 → 贴图 → 模型 → ysm.json |
| 26 | 同 16..25，但子实体**名字在头部**，且走 载具/投掷物 两条列表 |
| 27+ | 子实体名字挪到**尾部**，一个子实体可带多个 submodel |

三种布局的 `ParseModels` 本体一致，只有 `format>15` 才有 sha256 前缀。

## 已能做什么

- `.ysm` → 模组皮肤目录：`--skin <id>` 会直接写出 `<id>.json`（几何）、`<id>.png`（贴图），
  V1/V2/V3 都会带 `<id>.animation.json`；附属模型（arm、投掷物等）写成 `<id>_<名字>.json`。
  这套文件丢进 `horizon-mod-data/touhou_little_maid/skins/` 就能被模组的 `local_catalog()` 认出来。
- V3 几何反推已对齐 C++：骨骼 pivot/rotation、方盒 origin/size、逐面 uv 全部一致（复杂样本 5 骨骼 4 方盒 + 2 个投掷物子实体 + 控制器，逐字段比对 0 差异）。

## 用法

```bash
cargo build --release

# 单文件或整个目录都能喂
./target/release/ysm-decrypt -i skins/xxx.ysm -o out
./target/release/ysm-decrypt -i skins/ -o out

# 直接产出模组皮肤文件
./target/release/ysm-decrypt -i skins/xxx.ysm -o skins/ --skin my_maid
```

输出：

- V1/V2：`out/<名字>/models/main.json`、`models/arm.json`、`animations/main.animation.json`、`textures/default.png`、`ysm.json`
- V3：`out/<名字>/_decrypted.bin`（二进制模型流）、`main.json` / `arm.json` / `projectiles_*.json`（几何）、`anim_*.json`（动画）、`textures/*`
- 调试：设 `YSM_DEBUG_DIR=<目录>` 会把 chacha 后 / MT 后的中间数据落盘，便于和 C++ 交叉比对

## 已踩过的坑（照抄 C++ 语义才对得上）

1. **CityHash 被魔改**：`k0/k1/k2` 与 `Hash128to64` 全部换成 YSM 私有常量（`0xE4986A230E5AAA17` / `0x91AF10802CAB25A5` / `0xAF29CE778879D9C7` / `0xDE0F6EE09BDBAB91`），直接用官方 cityhash 会校验失败。
2. **V2 的 realKey 是 32 字节但只当前 16 字节用**（C++ 用 AES-128 忽略后 16 字节）。
3. **AES 不解 padding**：密文整块解密，zlib 解压时忽略尾部填充。
4. **魔改 XChaCha20**：`rounds = 10*(hash%3)+10`，且 hchacha 也吃这个轮数；每块解完用**明文**哈希 `XOR` 进 `state[4..16]`（含计数器字）。
5. **MT19937-64 的第 29 位右移要带掩码** `& 0x5555_5555_5555_5555`，否则和 libstdc++ 对不上。
6. **魔改 zstd**：块头大小字段和 `0xD4E9` 异或、块类型 0/1/2/3 映射成 standard 的 2/1/3/0，校验位要清掉，洗白后才能用标准解码器。
7. **V3 的玩家模型在流的最后**：音效 → 函数 → 语言 → 载具/投掷物 → 动画 → 控制器 → 贴图 → 模型(1=main,2=arm) → ysm.json；模型不在子实体段里，跳错任何一段都会读崩。
8. **方盒要从面反推**：v3 存的是编译后的四边形面（顶点 ×16、法线、uv），`restore_blockbench_cube` 靠法线/UV 切线猜三轴、枚举 6 种排列 × 8 种符号挑「UV 方向最像」的旋转，再算包围盒和每面 uv。照抄这个过程才能得到和原模型一致的尺寸与贴图方向。
9. **V3 头带 UTF-8 BOM**，且版本号不是数字（是文本头），靠 `YSGP` 后 4 字节是否为 1/2 区分。
10. **动画的“单帧摊平”规则**：只有一个关键帧、时间 0、无 pre、lerp 为线性时，值要直接写成值本身（`"0.0": 0`），不能包成关键帧对象；否则原版不认。
11. **三元素 molang 要化简**：三元素同类型且等值时输出单值（浮点近 0 归 `0`），不等才输出三元数组；`lerp_mode` 只在 step/catmullrom 时写，线性不写。
12. **两种时间格式不能混**：关键帧键用定点 6 位去尾零（`formatFixedTrimmed`，0 特判成 `"0.0"`），timeline/sound_effects 的键用 6 位有效数字（`formatGeneral`，音效 0 也特判 `"0.0"`）。
13. **loop 有三档**：1=`true`，3=`"hold_on_last_frame"`，其余不写；`animation_length` 是帧数/20 且为 0 或非有限值时不写。
14. **关键帧 pre/post 顺序**：hasPre 标志后才读第二组 molang，且**先读的那组是 pre、后读的是 post**，别弄反。

## 真实模型验证（5 个社区 `.ysm`）

| 模型 | format | 结果 |
| --- | --- | --- |
| 兔子洞 | 1 | 11 万方块全解；动画 5 个文件与 C++ 0 差异 |
| 特蕾西娅（明日方舟） | 9 | 几何/动画 0 差异 |
| 星穹铁道-花火 2.2 | 15 | 几何 0 差异，动画 0 差异 |
| 洛西（终末地） | 26 | WebP 贴图已转 PNG |
| 长风 1.0 | 26 | 7784 方块、570 骨骼，全部解出 |

比对方法：同一输入分别喂本工具和 C++ 版，按结构递归比对数值（容差 2e-3）。动画 JSON 在真实样本上 **0 差异**；几何有极少数退化方块（零面积 UV 的薄片）会选出镜像等价的另一种基向量写法，按面还原到世界空间后视觉一致。

## 测试

```bash
cargo test --release
```

`tests/data/` 里是三个自建样本（同一套 Bedrock 工程分别打包成 v1/v2/v3），断言解密后的文件集合、PNG/JSON 头、V3 模型流的 sha256，以及篡改后必须报错。
