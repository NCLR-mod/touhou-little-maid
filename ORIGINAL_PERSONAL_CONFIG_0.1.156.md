# Original maid personal settings (0.1.156)

Original source pin TartaricAcid/TouhouLittleMaid 8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6:
- MaidConfigManager.java blob a5dcfcd4c8b1692fd353331ef21fc0856e29a688
- MaidConfigContainerGui.java blob b9b03c958dd32b527abf43824ee2285b3f8db3e2
- MaidSoundFreqEvent.java blob 130019da73507f9bab6bab2f7dfe8a907cb10bf2

Restore supported personal preferences rather than inert controls:
- A settings button opens a distinct owner-validated view (5; 4 stays retired skin picker).
- Chat bubble defaults on, can be independently hidden, including an already-active bubble.
- Voice frequency defaults 100%, +/-10% in the exact source range. It gates probability, not volume, and explicit preview bypasses the frequency limit (existing cooldown and mute bauble remain). NCLR chooses probability server-side so every client hears an agreed broadcast; the original Java event chooses on each client. Existing voice assets and normal sound volume are unchanged.
- Original pickup-type previous/next uses the existing Items/Experience/All attachment; old main-page control stays. Settings use reserved SIT slot SWAP commands, scoped to the authorized view and ignored outside it, except for opening. Config page cannot move or replace inventory, including delayed packets. No skin switching.
- Persist show-chat and sound probability on the entity and in portable maid photo/slab content. Reject malformed data instead of silently overwriting it. Old saves default on/100%.
- Original backpack/back-item display switches and climb/door/gate settings remain absent until their actual render/navigation implementations are available; no claimed UI parity for unsupported features.
- Native 133 tests passed, 1 pre-existing ignored. Tests cover exact 10% steps, real SDK typed NBT roundtrip, preview probability, invalid values, scaled UI hitboxes and reserved/stale wire validation. Actual WASM build 25.94s, 1408 ZIP entries, 1340 resources/61 Rust, exact stage bytes and two changed localization files. iOS UI and speech behavior remain to be tested.

- Official Pulley verifier passed all three std library links, package/API/init and registration.
