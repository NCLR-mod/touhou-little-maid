# Original accessory revival
Pinned upstream TLM 8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6:
- BaubleManager 5df8733cca441224aeb756cf4eb31c6eb1438b9e
- BaubleItemHandler c3ad5ffed0d68c8db64b69fb96cff4c8d434a2c3
- UndyingTotemBauble f447f1b6b778d94aaaca4372c2206048851ab3e0
- ExtraLifeBauble cc9a2e76b331f19e5d808bf0f007693583774afe
- EntityMaid c3b207c2b2343ddfb0e4f9a53958603e60f5b6b5
- InitItems 0462e3ee421991da90e530e0dc34e2fcbbf8164d

Vanilla totem is now accepted in the actual unlocked accessory slots (the prior offhand route remains available). On real LivingDeath, read the merged bypasses_invulnerability damage tag, select the first qualifying accessory by ascending slot, consume exactly one totem or one durability of the six-use elixir, then set positive health before veto in a native transaction that journals both the attachment and mob health. Totem clears effects and applies original regeneration II 900t, absorption II 100t, fire resistance I 800t; elixir full HP instead. Preserve exact inventory components, locked slots, old IDs and saves. Native death hooks run after ordinary hand totem protection; that existing engine handling is retained. A server particle burst and vanilla sound are used; SDK has no entity-event-35 tracked emitter or original advancement trigger, so those are not claimed exact. On unknown damage tags or unavailable effect keys, no protection is granted. Actual iOS gameplay still requires verification.
