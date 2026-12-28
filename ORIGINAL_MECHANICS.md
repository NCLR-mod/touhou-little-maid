# Original mechanics restoration / NCLR 26.3
Reference: official TartaricAcid/TouhouLittleMaid 1.20 branch, game mechanism only.
Files compared: MultiBlockAltar.java and altar_south.nbt, spawn_box/reborn_maid altar recipe JSON,
EntityFairy, MiscConfig, TaskManager, FavorabilityManager, ItemSmartSlab.
- Original altar geometry: 20 red wool/concrete, 18 logs, 6 posts; actual four rotations.
  Right-click torii center with Hakurei gohei, place one component on each pillar, empty hand removes.
  Escrow persists per player. Sneak-use gohei to refund, including after damage.
  Actual native 1.20.1 recipe: diamond or film, lapis, gold ingot, redstone, iron ingot, coal; 0.50 P.
  Unlike original, NCLR keeps source blocks rather than replaces them with TileEntityAltar; initial summon
  directly spawns untamed maid instead of gift box. Pillar contents are status feedback, no floating item render yet.
- Fairy: overworld night, bounded range, flying native vex placeholder, targeted real thrown danmaku,
  nominal 0.16 P per kill (2 items, 0.08 each). P items right-click to credit, cap 5.00.
  Fairy original model/animation, natural spawning integration and power orb auto-pickup remain gaps.
- First-login bound initial soul slab once; preserve existing portable-slab state, work modes 24/25.
- Film stores ownership, work and affection after death penalty; altar revive restores these values
  with full health, does not duplicate equipment. Original grave, owner-controlled bag recovery, shrine,
  full altar recipe library, home and pickup toggles, skin selector and chair/cushion remain gaps.
- Original work modes not locked by affection. Remove artificial gating; keep existing additional cook/brew.

## Second pass
- Restored 28 exact additional original altar recipes for registered items, preserving original P costs and ingredient counts (vanilla-equivalent Forge tags; no unsupported tag host calls).
- Summoning now produces the original licensed cake box visual with multi-click opening and delayed stage completion; fairy now uses original licensed new_maid_fairy Bedrock cuboid texture/geometry converted into animated wing OBJ meshes. Vex remains the movement template only.
- Added home radius / follow toggle and pickup toggle, passive 9-slot inventory without a backpack, reserved existing expanded backpack indices for compatibility; native ground equip disabled. Home state and pickup preserved in portable slabs; distance-follow teleport seeks safe loaded blocks.
- Bow, arrow crossbow, trident and maid danmaku now use physical engine projectiles rather than immediate damage, with friendly-impact protection. Firework crossbow remains a simplified effect. Existing fishing/work, affection, cook/brew, GUI and assets retained.
- Remaining parity work: 45-slot full backpack migration, altar floating item display, shrine/grave recovery, true PowerPoint orb pickup, fairy spawn/variants, rideable cushion and skin selector. These are not represented as finished.

## Third pass
- Original shrine visual and collision shapes, owner-bound film storage, sneak retrieval, health-threshold revival (creative bypass; survival health reduced to 0.25, matching official source). NCLR sanctuary crafting recipe is an explicitly documented accessibility fallback until original structure loot is ported. Player escrow prevents loss if shrine is removed; no floating film rendering yet.
- Fairy dropped power tokens now credit P automatically near survival/adventure players; overflow converts to XP at original 4:1 ratio. Ordinary right-click P tokens still work. Gohei holding displays P HUD when GUI is visible.
- Source art: original new_maid_fairy, cake_box and shrine geo/texture from TartaricAcid's CC BY-NC-SA 4.0 assets. No generated textures; OBJ geometry derived from original data. 

## Verified 0.1.97 package
- Exact NCLR V2.2.1 production WASM linker/API/initialization/registration passed, including all three supplied standard libraries.
- 2/2 source unit tests passed; production build pinned previously verified SDK dependency lock. Actual 26.3 catalogue: 5 entity rows 0 errors; 44 item definitions 0 model/texture errors; all 561 packaged assets/data byte-identical. ZIP CRC, mod ID, manifest and WASM SHA512 verified.
- HMOD SHA256: `8a451b1816ed2f56c87a2d3d15fcc4409be916b59c54cf7603411c9104d5a701`.
- The delivered file is named 车万女仆.hmod. Device rendering, combat, altar placement and revival still require real gameplay testing. 

## 0.1.98 – inventory, tombstone, cushion
- Original 9 / 21 / 33 / 45 inventory sizes. Additional slots are at new saved indices 100..108; all old equipment, accessories, backpack and device slots remain unchanged. Two-page management UI, all production/consumption, pickup/wireless IO and craft scans use the new logical storage indices. Ender backpack keeps 9 local + 27 remote; other special backpacks preserve prior behavior plus baseline storage.
- Native original tombstone OBJ/texture (CC BY-NC-SA) collects the finalized death drops, bag, film, and any remaining equipment after clearing its slot. Owned grave is persistent, invulnerable; ordinary use is atomic all-or-nothing and sneak retrieves fitting stacks, preserving overflow. If spawn/storage fails, owner-protected unlimited-lifetime drops remain. This is safer than dropping overflow on the ground.
- Original cushion model/texture and recipe. Native rideable seat with owner recovery and maid sitting/fishing near an owned seat. Multiple model selection/configuration still pending. 
- Work not yet built/tested at this checkpoint.
- Added three authentic original built-in character models (Hakurei Reimu, Kirisame Marisa, Izayoi Sakuya) with body/head/limb native OBJ parts, simple walk/sit/look/held item poses and a bounded one-handle-per-client-tick load. Existing WineFox remains default. Click model name in management GUI, right-click to cycle backwards; choice persists in world, soul slab and film. External/custom YSM import and the full original online model gallery are still not implemented.
- Changed cake box, tombstone and cushion to neutral, peaceful-safe native templates to prevent monster categorization/despawn. Grave death fallback preserves owner-locked drops. Static original model UV range and index checks passed for 18 new model parts, 7 actual entity rows passed, 45 item definitions have no missing model/texture links.

### 0.1.98 实际 NCLR 构建验收（2026-12-28）
- NCLR V2.2.1 SDK `cargo check --locked --lib` 和 `cargo test --locked --lib`（4/4）通过；正式 WASM build/check 通过。
- 官方生产 verifier: 三套 std 链接、包链接/API/init/registration 通过；ZIP CRC、ID `touhou_little_maid`、WASM SHA512、618 资源逐字节通过。7 个真实实体行、45 个物品模型/贴图检查通过。
- 正式 HMOD SHA256 `cb7ba1f54e3b78b36050147a40d580c97f4fe8c824137e409e3a7949ee35dc20`。未声明实机视觉或游戏行为测试通过。

## 0.1.99 – altar offering display and native entity identity
- Mod entity join, death, drops and both sides of interaction now resolve actual mod identity when a native template reports a vanilla kind. Prevents a villager prototype's normal trade UI from swallowing tombstone, cushion, or cake box interactions.
- Six original pillars now show the owner’s offering items, with slow rotation/bobbing, from a small client-only synced projection (position + item IDs only; actual item NBT and escrow remain server-side). No real duplicate item entities. 66 standalone models reference actual 26.3 vanilla models/textures or existing original mod textures; no hand-drawn images. Special-renderer shield/chest variants and other unknown items show a fallback label rather than a missing-model cube. Visuals currently owner-local and aren't yet verified on a real device.
- Verified: actual NCLR 2.2.1 SDK check, 5/5 native tests, official optimized WASM build (1m43s with cached SDK), production linker/API/init/registration; all 3 stdlibs, ZIP CRC, mod ID, SHA512, 684 resource bytes, 7 entity definitions, 45 item definitions passed. All 66 display model parents/textures and UV ranges checked against 26.3 and mod original assets. SHA256 `6ec4a22b4af927f996c76d931d21fad9fa953a1b37c179463dcae3e0a9591c8c`; real device visual behavior still pending.

## 0.1.100 – original three work shifts and actual bed sleeping
- Exact day/night/all-day schedules from the original author's wiki: day work 0–11999, leisure 12000–15999, rest 16000–23999; night rest 0–7999, leisure 8000–11999, work 12000–23999. Existing previously unscheduled maids remain all-day until selected; newly tamed maids default to day, recorded old compass schedules default day. GUI日程 button cycles both directions and persists in world, soul slab and film. Film also stores schedule/home/pickup.
- Rest mode searches loaded valid, unoccupied vanilla bed heads near the recorded sleep point/home/current position; uses official NCLR living_start_sleeping/stop_sleeping supported by trader/villager templates, does not mark sleep/favor on failed calls or duplicate bed occupation. Bounded cached navigation and client pose transform, sleeping now wakes at work, on manual stand/wait, during management, or damage. Original special maid bed not registered; vanilla bed fallback. Leisure uses safe floor bounded local wandering, or follows the owner; work location is a radius rather than requiring returning to the exact anchor after each action.
- Original behavior reference: https://github.com/TartaricAcid/TouhouLittleMaid/wiki/添加新的工作模式（中）. Device gameplay and sleep model pose must still be tested, no claim of full original Brain equivalence.
- Verified 0.1.100: actual NCLR V2.2.1 native SDK check + 6/6 tests, official WASM build (1m31s) and check, production linker/API/init/registration, all 3 stdlibs, 684 resources identical, ZIP CRC/ID/SHA512, 7 entity rows, 45 item definitions. SHA256 `8a5ad0fc5e026e31c98cac0510b1890f47c14db46db40053c5f18cf3117c375e`. Real device sleep animation and actual AI behavior require play testing.

## 0.1.101 – original fairy appearance variants and ranged rhythm
- Original author source snapshot https://github.com/TartaricAcid/TouhouLittleMaid/tree/8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6: all 18 hair colours and rare named visual in both adult and baby model sets, unchanged 38 licensed PNGs and original baby Bedrock geometry fetched directly (all upstream Git blob hashes verified; CC BY-NC-SA original asset attribution). 114 standalone model aliases over original adult/baby meshes and exact texture references. Native persisted variant chosen once, original independent 5% rare name and 10% baby chances, baby 0.75 native scale, 20% flight speed increase and twice P reward. Existing fairies randomize only on first join without variant. No music or audio assets added.
- Native rendering lazy-resolves one handle/tick, falls back to original base mesh without permanently disabling render on transient misses. Baby wings use authentic original pivots. Bounded darker natural sites in Overworld; no lit surface spawn during day, cave darkness allowed. 90% aimed and 10% three-bullet fan with 30° spread, gravity-free projectile and continuous <6 block targeting for about 20 ticks. Native snowball damage remains fixed at 2.5 and spawn cadence bounded; exact original dynamic damage, scarecrow POI and fully original day/night spawn tables remain unimplemented. All 38 textures and 114 model UV/index links checked; actual compile/gameplay validation pending.
- Verified 0.1.101 actual NCLR production WASM build/check/init/API/registration, three stdlibs, full 8/8 native Rust tests compiled against the exact cached real NCLR SDK rlib, ZIP CRC, ID, SHA512, 840 resource files byte-identical, 7 actual entity rows and 45 item definitions. Hash `99e8829060e6a1ece26e3035b3f54c82ff5be6421ad45fca6a176f9a82441828`. All official source textures/mesh links audited; real mobile rendering and encounter behavior require play testing.

## 0.1.102 – original Granite Inari Fox (scarecrow)
- Original authored two-part models, original textures and animated item icon/metadata, original exact altar recipe: 2 hay blocks + 2 granite + 2 redstone, 0.20 P. Uses NCLR's actual native double-plant placement definition (both halves and corresponding facing preserved), declared facing states, custom directional placement and support check, non-replaceable block with native partial shapes. Original lower-only loot condition prevents duplicate drops. The mod's native upper collision is a rotation-independent union and placement is conservatively limited to empty space above.
- Actual original default 48-block X/Z square prevention (97×97), implemented with bounded world-scoped persisted index from committed block_changed events, validates loaded records and never force-loads or scans terrain. Hooks update on placement/removal, saves every 5s/normal shutdown. Natural custom fairy spawning checks this original range. Existing fairies are not killed or removed by placement. Only Overworld (the currently implemented naturally spawning fairy dimension); direct chunk-storage edits are not observed by committed block hooks. Source originals verified by Git blob hashes from 8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6; 9 native tests including range/serialization and model audit, actual game placement/saving need device verification.
- Verified 0.1.102 actual NCLR production WASM build (1m11s), package check and registry/initialization/API/linker across three stdlibs; 9/9 full native Rust tests against actual cached SDK; 852 packaged resources byte-identical, ZIP CRC, ID, SHA512, 7 entity rows, 46 item model definitions. SHA256 `2077f85774013c1c89d561588a6e3d569e55960bc2a3b4b9afda2b451c6d7c71`. Both authored block models and item texture references present. Native block-state double-placement behavior and world-index persistence still require real device testing.
