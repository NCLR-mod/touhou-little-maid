# Original crafting-table backpack storage (0.1.169)

Read-only source pin TartaricAcid/TouhouLittleMaid 8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6:
- CraftingTableBackpackContainer.java 1af709f6411c680f50dfe6cff6d7c05a4975da38: addBackpackInv indices 6..17, six columns/two rows, separate 3x3 transient craft grid, result from real recipe manager, return ingredients on closure.
- CraftingTableBackpackContainerScreen.java a57966aea14200c3bde79d3765f0b4c50265c339: real original screen, backpack and crafting sections.
- CraftingTableBackpack.java ab8389d875e0862897e05fa0495a0866bfa03ac9: original capacity 18, takeoff dropRelativeItems.
- IMaidBackpack.java d39006dda3720d69d4a8c10423dd5ebdff8860c8: actual takeoff/drop semantics.
All retrieved blobs verified against git hash-object.

Port: original 12 storage cells map to actual logical slots 6..17, same attachment and transport as .168 furnace/tank with distinct mode2 buttons 4/5. No collision with craft grid, result, board, player inventory. Preserve former 27-slot capacity and access to old overflow 18..26 on main page. Touch layout uses existing bounded left panel; not claiming pixel-for-pixel original Java screen. Right-click grid deposits one, selection is highlighted. Existing actual recipe lookup remains. No duplicate result persisted: legacy slot209 contained only recipe preview, discarded from decoded storage. Grid ingredients remain real saved items; clearing returns all ingredients to maid bag or refuses if no space. Recipe remainder enters vacated ingredient slot or same bag; crafting refuses entirely if output/remainder cannot fit. Exact item components and stack limits maintained. Prevent takeoff with occupied grid to avoid inaccessible items. Existing result delivery to maid bag intentionally preserved as a port adaptation; automatic original close-return-to-player and original takeoff/blacklist/full Forge behavior remain pending.

Native tests exercise actual attachment transfer between bag and grid, stale pages, previous furnace/tank, legacy preview deletion, clear and recipe remainder conservation and full bag refusal, scaled touch hitboxes. FakeHost does not implement actual player inventory getter/setter or real recipe engine; test recipe plan with real native ItemStacks, actual game UI/recipe/crafting behavior still requires iPad acceptance. No original resource bytes changed.
