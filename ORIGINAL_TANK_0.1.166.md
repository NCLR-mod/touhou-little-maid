# Original tank backpack, 0.1.166

Reference: TartaricAcid/TouhouLittleMaid pinned 8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6.
TankBackpackData.java f08b0eede29e47ea4c593b4d7a802eaca3a50c7f,
TankBackpackContainer.java b44a9939a69071a6cb1f27b7b5cfee3af0ced2ba,
TankBackpackContainerScreen.java 005cf38e43440ab8a425cb2fcdc3a0d9a44862ea,
original GUI PNG 994d5ea671287e985127f9c87b83ade8d6b0fcb4.
Verified original 10 bucket capacity and fill/drain modes, source atlas crop and gauge overlay.
Touch adaptation: choose real player bucket then corresponding control; strict extraction,
insertion and attachment write in one native server transaction. One bucket per action;
for stacked empty buckets require a free native player slot. Restrict to plain vanilla
water/empty buckets, not arbitrary Forge fluids. Existing water amount and attachment ID
preserved, no fake inventory items. Existing refill/extinguishing remain.
Source LayerMaidBackpack renders static model; no source dynamic equipped fluid renderer
verified. Did not invent one. Furnace progress/slot UI, arbitrary fluids, backpack-item
fluid transfer and extra original storage cells remain out of scope.
Native/loader tests are not iPad acceptance.
