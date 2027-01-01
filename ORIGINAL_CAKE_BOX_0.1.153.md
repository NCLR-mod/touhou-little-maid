# Original cake-box opening (0.1.153)

Source: TartaricAcid/TouhouLittleMaid at 8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6, verified Git blobs:
- EntityBox.java c9cab9ccead735098983815429091bd32e4327a5
- EntityBoxModel.java c2178d139cc8c693c25ae73b4e4d52654c3689cb
- EntityBoxRender.java 990a9799bf9d0b9718f7631f9c9256457ada4177
- cake_box.json 5dd389545ba18a1dcac4d9ca176bdf0a21b5ec23 (byte-identical to the existing original geometry)
- box.ogg 1f80e80cbcd312b2597c71c111123d4c66a73f16 (50,205 bytes)
- loot_tables/entities/box.json 946884026148b6f1e628d7bbb960007299feb671
- recipes/altar/spawn_box.json 14a1b547c9624f249bd94d43e6ee35899527d8af

Seven exact source textures, 1..7 (source clamps a random 0..7); persistent synchronized selection, split the existing exact source geometry into bottom, x1, x2, z1, z2, top without changing cube UV coordinates or old assets. At stage 0 lid shown; stage 1 lid removed; stage 2 all four actual wall meshes swing outward independently around their original pivots, at original signed 0.023998277 radians per tick over 60 ticks, cap 82.5 degrees. No redraw or per-frame mesh rebuild. Client reads synchronized stage/variant and sparse five-tick countdown, interpolates between updates. A per-loaded-box UUID/level registry processes 101-tick automatic opening; existing relative timer save remains compatible, checkpoint granularity is five ticks (old boxes used 100), no repeated area scan. On release, keep actual native maid spawn then box discard; failed spawn leaves the reward intact, failed discard removes the provisional maid. Spawn one real paper from the original loot, use native original explosion particles and original box sound (manual stage change pitch 1, final click pitch 2). Native drop or join veto can prevent the paper; no retry that might duplicate it.

The original altar recipe uses a pre-existing real maid passenger concealed inside the box, revealed on lid removal; the existing port's deferred native maid spawn at final opening is intentionally retained pending safe mount position/invisibility/save integration. Therefore the visual state and countdown are restored, not exact Java passenger behavior. No maid ownership, work modes, existing save IDs, or old assets changed.

Native tests: 120 passed, one existing resource-dependent test ignored. Actual iOS animation, loot, sound and model baking still need device verification.
