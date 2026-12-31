//! Original 5x5 picnic mat. A single authoritative centre stores nine
//! component-preserving food stacks; auxiliary blocks never drop anything.
use super::maid_items as items;
use mod_api::*;
use std::sync::{Mutex, OnceLock};
pub const ID: &str = "touhou_little_maid:picnic_mat";
const PART: &str = "touhou_little_maid:picnic_mat_part";
const BASKET: &str = "touhou_little_maid:picnic_basket";
const STORAGE: &str = "picnic_food";
static BROKEN: Mutex<Vec<(LevelRef, [i32; 3])>> = Mutex::new(Vec::new());
static KEY: OnceLock<ItemKey> = OnceLock::new();
const MODELS: [&str; 4] = [
    "touhou_little_maid:block/picnic_mat",
    "touhou_little_maid:block/picnic_basket_food",
    "touhou_little_maid:block/picnic_bread",
    "touhou_little_maid:block/picnic_cake",
];
static MESH: Mutex<Option<[ModelRef; 4]>> = Mutex::new(None);
pub fn models() -> Vec<String> {
    MODELS.map(str::to_owned).to_vec()
}
pub fn refresh(h: &dyn ClientHost) {
    let handles: Vec<_> = MODELS
        .iter()
        .filter_map(|s| {
            Identifier::parse_namespaced(s).and_then(|id| h.render_assets().model(&id).ok())
        })
        .collect();
    *MESH.lock().unwrap_or_else(|e| e.into_inner()) = handles.try_into().ok();
}
const OFFSETS: [[i32; 2]; 24] = [
    [-2, -2],
    [-1, -2],
    [0, -2],
    [1, -2],
    [2, -2],
    [-2, -1],
    [-1, -1],
    [0, -1],
    [1, -1],
    [2, -1],
    [-2, 0],
    [-1, 0],
    [1, 0],
    [2, 0],
    [-2, 1],
    [-1, 1],
    [0, 1],
    [1, 1],
    [2, 1],
    [-2, 2],
    [-1, 2],
    [0, 2],
    [1, 2],
    [2, 2],
];
fn name(d: [i32; 2]) -> String {
    format!("p{}{}", d[0] + 2, d[1] + 2)
}
fn side_offset(s: BlockState, h: &dyn Host) -> Option<[i32; 2]> {
    let states = h.block_states();
    let val = s.property(&states, "part").ok().flatten()?;
    let bytes = val.as_bytes();
    if bytes.len() != 3
        || bytes[0] != b'p'
        || !(b'0'..=b'4').contains(&bytes[1])
        || !(b'0'..=b'4').contains(&bytes[2])
    {
        return None;
    }
    let d = [
        i32::from(bytes[1] - b'0') - 2,
        i32::from(bytes[2] - b'0') - 2,
    ];
    (d != [0, 0]).then_some(d)
}
fn source(h: &dyn Host, l: LevelRef, p: [i32; 3]) -> Option<([i32; 3], &'static str)> {
    if !l.is_loaded(h, p) {
        return None;
    }
    let s = l.block_state(h, p)?;
    let f = facing(s, h)?;
    match s.block().id(h).as_str() {
        ID => Some((p, f)),
        PART => {
            let [x, z] = side_offset(s, h)?;
            Some((offset(p, [-x, -z]), f))
        }
        _ => None,
    }
}
fn loaded(h: &dyn Host, l: LevelRef, p: [i32; 3]) -> bool {
    l.is_loaded(h, p) && OFFSETS.iter().all(|d| l.is_loaded(h, offset(p, *d)))
}
pub fn intact(h: &dyn Host, l: LevelRef, p: [i32; 3]) -> bool {
    if !loaded(h, l, p) {
        return false;
    }
    let Some((c, f)) = source(h, l, p) else {
        return false;
    };
    c == p
        && OFFSETS
            .iter()
            .all(|d| source(h, l, offset(p, *d)) == Some((c, f)))
}
fn offset(p: [i32; 3], d: [i32; 2]) -> [i32; 3] {
    [p[0].saturating_add(d[0]), p[1], p[2].saturating_add(d[1])]
}
fn face(y: f32) -> &'static str {
    match ((y.rem_euclid(360.) / 90. + 0.5).floor() as i32).rem_euclid(4) {
        0 => "north",
        1 => "east",
        2 => "south",
        _ => "west",
    }
}
fn facing(s: BlockState, h: &dyn Host) -> Option<&'static str> {
    match s.property(&h.block_states(), "facing").ok().flatten()? {
        "north" => Some("north"),
        "east" => Some("east"),
        "south" => Some("south"),
        "west" => Some("west"),
        _ => None,
    }
}
fn space(h: &dyn Host, l: LevelRef, p: [i32; 3]) -> bool {
    l.is_loaded(h, p)
        && l.block(h, p).is_some_and(|b| {
            matches!(
                b.id(h).as_str(),
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            )
        })
        && l.block_face_sturdy(
            h,
            [p[0], p[1].saturating_sub(1), p[2]],
            BlockFace::Up,
            SupportType::Full,
        ) == Some(true)
}
fn say(h: &mut dyn ServerHost, p: PlayerRef, message: &str) {
    let _ = p.action_bar(h, Text::literal(message));
}
fn flags() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
}
type Food = [Option<ItemStack>; 9];
fn edible(h: &dyn Host, s: &ItemStack) -> bool {
    ItemResource::of(s)
        .value(h, &ComponentId::new("minecraft:food").unwrap())
        .is_some_and(|t| matches!(t, Tag::Compound(_)))
}
fn cap(h: &dyn Host, s: &ItemStack) -> u32 {
    match ItemResource::of(s).value(h, &ComponentId::new("minecraft:max_stack_size").unwrap()) {
        Some(Tag::Int(n)) => n.clamp(1, 99) as u32,
        _ => h.max_stack_size(s.item()).unwrap_or(1).clamp(1, 99),
    }
}
fn decode(h: &dyn Host, d: &Compound) -> Option<Food> {
    let mut out: Food = std::array::from_fn(|_| None);
    let Some(t) = d.get(&STORAGE.into()) else {
        return Some(out);
    };
    let Tag::Compound(raw) = t else { return None };
    for i in 0..9 {
        if let Some(t) = raw.get(&format!("slot{i}").as_str().into()) {
            let Tag::Compound(n) = t else { return None };
            let st = ItemStack::from_nbt(h, n)?;
            if !edible(h, &st) || st.count() > cap(h, &st) {
                return None;
            }
            out[i] = Some(st);
        }
    }
    if raw.len() != out.iter().flatten().count() {
        return None;
    }
    Some(out)
}
fn encode(h: &dyn Host, food: &Food) -> Option<Compound> {
    let mut raw = Compound::new();
    for (i, s) in food.iter().enumerate() {
        if let Some(s) = s {
            raw.insert(
                format!("slot{i}").as_str().into(),
                Tag::Compound(s.to_nbt(h)?),
            );
        }
    }
    Some([(STORAGE.into(), Tag::Compound(raw))].into())
}
fn insert(h: &dyn Host, food: &mut Food, stack: &ItemStack) -> u32 {
    if !edible(h, stack) {
        return 0;
    }
    let mut left = stack.count();
    let max = cap(h, stack);
    let resource = ItemResource::of(stack);
    for empty in [false, true] {
        for dest in food.iter_mut() {
            if dest.is_none() != empty {
                continue;
            }
            let existing = match dest {
                Some(s) if resource.matches(s) => s.count(),
                Some(_) => continue,
                None => 0,
            };
            let n = left.min(max.saturating_sub(existing));
            if n == 0 {
                continue;
            }
            *dest = resource.to_stack(existing + n);
            left -= n;
            if left == 0 {
                return stack.count();
            }
        }
    }
    stack.count() - left
}
// Food is physically transferred before native use. Keep exact affected
// local bag slots for the original hand-memory restore; never overwrite a
// slot that another operation has changed. All inventory changes are
// journaled in a strict server transaction, with the BE replacement last.
use super::maid_inventory as inv;
#[derive(Clone)]
pub(crate) struct BorrowedHand {
    held: ItemStack,
    slots: Vec<(usize, Option<ItemStack>, Option<ItemStack>)>,
}
impl BorrowedHand {
    fn plan(
        h: &dyn Host,
        bag: &StackList<ItemResource>,
        held: &ItemStack,
    ) -> Option<(Self, StackList<ItemResource>)> {
        let (next, left) = inv::pickup_plan(h, bag, held)?;
        if left != 0 {
            return None;
        }
        let slots = inv::bag_indices(inv::local_capacity(h, bag))
            .filter_map(|i| {
                let before = inv::peek(bag, i);
                let after = inv::peek(&next, i);
                (before != after).then_some((i, before, after))
            })
            .collect::<Vec<_>>();
        (!slots.is_empty()).then_some((
            Self {
                held: held.clone(),
                slots,
            },
            next,
        ))
    }
    fn restore(
        &self,
        h: &dyn Host,
        d: &StackList<ItemResource>,
    ) -> Option<StackList<ItemResource>> {
        let cap = inv::local_capacity(h, d);
        let mut next = d.clone();
        for (i, before, after) in &self.slots {
            if !inv::bag_indices(cap).any(|j| j == *i)
                || inv::peek(d, *i).as_ref() != after.as_ref()
            {
                return None;
            }
            if next.len() <= *i {
                next.resize(*i + 1, None);
            }
            next[*i] = before.as_ref().map(|s| (ItemResource::of(s), s.count()));
        }
        Some(next)
    }
    pub(crate) fn valid(&self, h: &mut dyn ServerHost, e: EntityRef) -> bool {
        inv::storage(h, e.id())
            .ok()
            .is_some_and(|d| self.restore(h, &d).is_some())
    }
}
pub(crate) fn meal_candidates(h: &dyn Host, l: LevelRef, c: [i32; 3]) -> Vec<(usize, ItemStack)> {
    if !intact(h, l, c) {
        return Vec::new();
    }
    h.block_entity(l, c)
        .and_then(|be| be.data(h))
        .and_then(|d| decode(h, &d))
        .map(|f| {
            f.into_iter()
                .enumerate()
                .filter_map(|(i, s)| s.map(|s| (i, s)))
                .collect()
        })
        .unwrap_or_default()
}
fn extract_one(food: &mut Food, i: usize, expected: &ItemStack) -> Option<ItemStack> {
    let old = food.get(i)?.as_ref()?;
    if old != expected || old.count() == 0 {
        return None;
    }
    let mut one = old.clone();
    one.set_count(1).ok()?;
    food[i] = if old.count() == 1 {
        None
    } else {
        let mut left = old.clone();
        left.set_count(old.count() - 1).ok()?;
        Some(left)
    };
    Some(one)
}
fn replace_storage(h: &dyn Host, mut raw: Compound, food: &Food) -> Option<Compound> {
    raw.extend(encode(h, food)?);
    Some(raw)
}
fn move_hand(
    h: &mut dyn ServerHost,
    tx: &Transaction,
    e: EntityRef,
    slot: EquipmentSlot,
    before: Option<&ItemStack>,
    after: Option<&ItemStack>,
) -> Result<(), ()> {
    let li = h.living(e).ok_or(())?;
    let place = ItemPlace::Strict(Box::new(ItemPlace::Equipment {
        entity: e.id(),
        slot,
    }));
    if li.equipment(h, slot).as_ref() != before || place.stack(h).as_ref() != before {
        return Err(());
    }
    if let Some(old) = before {
        if place.extract(h, tx, &ItemResource::of(old), old.count()) != old.count()
            || place.stack(h).is_some()
        {
            return Err(());
        }
    }
    if let Some(new) = after {
        if place.insert(h, tx, &ItemResource::of(new), new.count()) != new.count() {
            return Err(());
        }
    }
    if li.equipment(h, slot).as_ref() != after || place.stack(h).as_ref() != after {
        return Err(());
    }
    Ok(())
}
pub(crate) fn take_for_meal(
    h: &mut dyn ServerHost,
    l: LevelRef,
    c: [i32; 3],
    e: EntityRef,
    slot: EquipmentSlot,
    index: usize,
    expected: &ItemStack,
) -> Option<(ItemStack, Option<BorrowedHand>)> {
    if e.level(h) != Some(l) || !intact(h, l, c) {
        return None;
    }
    let be = h.block_entity(l, c)?;
    let raw = be.data(h)?;
    let mut food = decode(h, &raw)?;
    let one = extract_one(&mut food, index, expected)?;
    let next = replace_storage(h, raw.clone(), &food)?;
    let li = h.living(e)?;
    let held = li.equipment(h, slot);
    let planned = if let Some(old) = held.as_ref() {
        let original = inv::storage(h, e.id()).ok()?;
        let (borrow, bag) = BorrowedHand::plan(h, &original, old)?;
        Some((borrow, original, bag))
    } else {
        None
    };
    h.transaction(|h, tx| {
        if be.data(h).as_ref() != Some(&raw) {
            return Err(());
        }
        if let Some((_, old, bag)) = &planned {
            if !inv::storage_unchanged(&inv::storage(h, e.id()).map_err(|_| ())?, old) {
                return Err(());
            }
            inv::BAG
                .set(h, Holder::Entity(e.id()), bag.clone())
                .map_err(|_| ())?;
        }
        move_hand(h, tx, e, slot, held.as_ref(), Some(&one))?;
        if be.replace_data(h, next) != Ok(true) {
            return Err(());
        }
        Ok::<(), ()>(())
    })
    .ok()?;
    Some((one, planned.map(|(borrow, _, _)| borrow)))
}
// Abort only if the original mat/seat is still valid. If it is broken,
// full, or the bag changed, leave the real food in the hand and displaced
// gear in the bag instead of fabricating a return or losing the item.
pub(crate) fn return_meal(
    h: &mut dyn ServerHost,
    l: LevelRef,
    c: [i32; 3],
    e: EntityRef,
    slot: EquipmentSlot,
    one: &ItemStack,
    borrow: Option<&BorrowedHand>,
) -> bool {
    if !intact(h, l, c) {
        return false;
    }
    let Some(be) = h.block_entity(l, c) else {
        return false;
    };
    let Some(raw) = be.data(h) else { return false };
    let Some(mut food) = decode(h, &raw) else {
        return false;
    };
    if insert(h, &mut food, one) != one.count() {
        return false;
    }
    let Some(next) = replace_storage(h, raw.clone(), &food) else {
        return false;
    };
    h.transaction(|h, tx| {
        if be.data(h).as_ref() != Some(&raw) {
            return Err(());
        }
        if let Some(b) = borrow {
            let current = inv::storage(h, e.id()).map_err(|_| ())?;
            let bag = b.restore(h, &current).ok_or(())?;
            inv::BAG
                .set(h, Holder::Entity(e.id()), bag)
                .map_err(|_| ())?;
        }
        move_hand(h, tx, e, slot, Some(one), borrow.map(|b| &b.held))?;
        if be.replace_data(h, next) != Ok(true) {
            return Err(());
        }
        Ok::<(), ()>(())
    })
    .is_ok()
}
pub(crate) fn finish_meal_hand(
    h: &mut dyn ServerHost,
    e: EntityRef,
    slot: EquipmentSlot,
    one: &ItemStack,
    borrow: Option<&BorrowedHand>,
) -> bool {
    h.transaction(|h, tx| {
        if let Some(b) = borrow {
            let current = inv::storage(h, e.id()).map_err(|_| ())?;
            let bag = b.restore(h, &current).ok_or(())?;
            inv::BAG
                .set(h, Holder::Entity(e.id()), bag)
                .map_err(|_| ())?;
        }
        move_hand(h, tx, e, slot, Some(one), borrow.map(|b| &b.held))?;
        Ok::<(), ()>(())
    })
    .is_ok()
}
fn stored_basket(d: Compound) -> Option<ItemStack> {
    let mut stack = ItemStack::of(*KEY.get()?);
    let custom: Compound = [("tlm_data".into(), Tag::Compound(d))].into();
    stack
        .set_components([("minecraft:custom_data".into(), Tag::Compound(custom))].into())
        .ok()?;
    Some(stack)
}
pub struct Basket;
#[mod_api::horizon_part]
impl ItemPart for Basket {
    fn use_on(&self, side: HostSide<'_>, e: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(h) = side else {
            return Some(InteractionResult::Consume);
        };
        let p = h.player(e.player)?;
        let l = p.level(h)?;
        if e.hand != Hand::Main
            || p.is_fake(h) != Some(false)
            || p.is_spectator(h) != Some(false)
            || e.face != [0, 1, 0]
            || !matches!(
                p.game_mode(h),
                Some(GameMode::Survival | GameMode::Creative)
            )
        {
            return Some(InteractionResult::Fail);
        }
        let c = [e.pos[0], e.pos[1].saturating_add(1), e.pos[2]];
        if !loaded(h, l, c)
            || !space(h, l, c)
            || !OFFSETS.iter().all(|d| space(h, l, offset(c, *d)))
        {
            say(
                h,
                p,
                "\u{9700}\u{8981} 5\u{00d7}5 \u{7684}\u{7a7a}\u{5730}\u{3002}",
            );
            return Some(InteractionResult::Fail);
        }
        let food = decode(h, &items::sub(h, e.stack))?;
        let data = encode(h, &food)?;
        let f = face(p.entity().rotation(h)?[0]);
        let center = h.block_state_id(&format!("{ID}[facing={f}]"))?;
        let sides: Vec<_> = OFFSETS
            .iter()
            .filter_map(|d| {
                h.block_state_id(&format!("{PART}[facing={f},part={}]", name(*d)))
                    .map(|s| (offset(c, *d), s))
            })
            .collect();
        if sides.len() != 24 {
            return Some(InteractionResult::Fail);
        }
        let creative =
            p.has_infinite_materials(h) == Some(true) && food.iter().all(Option::is_none);
        let place = ItemPlace::Strict(Box::new(ItemPlace::PlayerHand {
            player: p.uuid(),
            hand: Hand::Main,
        }));
        let mut applied = Vec::with_capacity(25);
        let ok = h
            .transaction(|h, tx| {
                if !creative && place.extract(h, tx, &ItemResource::of(e.stack), 1) != 1 {
                    return Err(());
                }
                for (q, s) in sides.iter().copied().chain([(c, center)]) {
                    if !space(h, l, q) {
                        return Err(());
                    }
                    let old = l.block_state(h, q).ok_or(())?;
                    if l.set_block(h, q, s, flags()) != Ok(true) {
                        return Err(());
                    }
                    applied.push((q, old, s));
                }
                if !intact(h, l, c) {
                    return Err(());
                }
                let be = h.block_entity(l, c).ok_or(())?;
                if be.replace_data(h, data.clone()) != Ok(true)
                    && be.data(h).as_ref() != Some(&data)
                {
                    return Err(());
                }
                Ok::<(), ()>(())
            })
            .is_ok();
        if !ok {
            for (q, old, made) in applied.into_iter().rev() {
                if l.block_state(h, q) == Some(made) {
                    let _ = l.set_block(
                        h,
                        q,
                        old,
                        flags() | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS,
                    );
                }
            }
        } else {
            let _ = p
                .entity()
                .play_sound(h, "minecraft:block.wood.place", 1., 0.85);
        }
        Some(if ok {
            InteractionResult::SuccessServer
        } else {
            InteractionResult::Fail
        })
    }
}
pub fn click(h: &mut dyn ServerHost, e: &mut RightClickBlockEvent<'_>) -> Option<Flow> {
    if e.click.hand != Hand::Main {
        return None;
    }
    let p = h.player(e.click.player)?;
    let l = p.level(h)?;
    let (c, _) = source(h, l, e.click.pos)?;
    if p.is_fake(h) != Some(false) || p.is_spectator(h) != Some(false) {
        return None;
    }
    let held = e.click.stack.filter(|s| edible(h, s));
    if held.is_none() && (e.click.stack.is_some() || p.entity().is_shift_key_down(h) != Some(true))
    {
        return None;
    }
    *e.cancellation_result = InteractionResult::SuccessServer;
    if !intact(h, l, c) {
        return Some(Flow::Cancel);
    }
    let Some(be) = h.block_entity(l, c) else {
        return Some(Flow::Cancel);
    };
    let Some(mut food) = be.data(h).and_then(|d| decode(h, &d)) else {
        return Some(Flow::Cancel);
    };
    let ok = if let Some(st) = held {
        let n = insert(h, &mut food, st);
        let data = encode(h, &food);
        n > 0
            && data.is_some_and(|data| {
                h.transaction(|h, tx| {
                    let hand = ItemPlace::Strict(Box::new(ItemPlace::PlayerHand {
                        player: p.uuid(),
                        hand: Hand::Main,
                    }));
                    if hand.extract(h, tx, &ItemResource::of(st), n) != n {
                        return Err(());
                    }
                    if be.replace_data(h, data) != Ok(true) {
                        return Err(());
                    }
                    Ok::<(), ()>(())
                })
                .is_ok()
            })
    } else if let Some(i) = food.iter().rposition(Option::is_some) {
        let st = food[i].take().unwrap();
        encode(h, &food).is_some_and(|data| {
            h.transaction(|h, tx| {
                super::give::give(h, tx, p.uuid(), &st)?;
                if be.replace_data(h, data) != Ok(true) {
                    return Err(());
                }
                Ok::<(), ()>(())
            })
            .is_ok()
        })
    } else {
        false
    };
    let _ = p.entity().play_sound(
        h,
        if ok {
            "minecraft:block.wood.hit"
        } else {
            "minecraft:block.note_block.bass"
        },
        0.7,
        1.,
    );
    Some(Flow::Cancel)
}
pub struct Mat;
#[mod_api::horizon_part]
impl BlockPart for Mat {}
#[mod_api::horizon_part]
impl BlockEntityPart for Mat {
    fn block_entity_ticks(&self, _: &dyn Host, e: &mut BlockEntityTicksEvent<'_>) {
        e.ticks = true;
    }
    fn block_entity_update_tag(&self, e: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(e.entity.nbt.clone())
    }
    fn pre_remove_side_effects(
        &self,
        l: &mut dyn LevelRandomHost,
        e: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        if l.state_block(e.state) != Some(ID) {
            return;
        }
        let data = e.entity.nbt.clone();
        if let Some(st) = stored_basket(data) {
            e.drops.push(st);
        }
    }
    fn block_entity_tick(&self, h: &mut dyn ServerHost, e: &mut BlockEntityTickEvent<'_>) {
        *e.reply = BlockEntityTickReply::Unchanged;
        let Some(l) = h.level(h.dimension()) else {
            return;
        };
        let p = e.pos;
        let Some(t) = l.game_time(h) else { return };
        // Spread the 25 cheap checks across the tick window; never flood chunk loads.
        if (t + p[0] as i64 + 3 * p[2] as i64).rem_euclid(10) != 0 {
            return;
        }
        let Some((c, f)) = source(h, l, p) else {
            return;
        };
        if c != p {
            if l.is_loaded(h, c) && source(h, l, c) != Some((c, f)) {
                let _ = l.destroy_block(h, p, false, None, false);
            }
            return;
        }
        if !loaded(h, l, c) {
            return;
        }
        if !intact(h, l, c)
            || std::iter::once(c)
                .chain(OFFSETS.iter().map(|d| offset(c, *d)))
                .any(|q| {
                    l.block_face_sturdy(
                        h,
                        [q[0], q[1].saturating_sub(1), q[2]],
                        BlockFace::Up,
                        SupportType::Full,
                    ) != Some(true)
                })
        {
            // The centre holder is temporarily out of the world during this callback.
            // Defer to level tick so the native pre-remove hook sees the actual saved food.
            let mut pending = BROKEN.lock().unwrap_or_else(|e| e.into_inner());
            if pending.len() < 128 && !pending.contains(&(l, c)) {
                pending.push((l, c));
            }
        }
    }
    fn block_entity_view_distance(
        &self,
        _: &dyn ClientHost,
        e: &mut BlockEntityViewDistanceEvent<'_>,
    ) {
        e.distance = 28.;
    }
    fn block_entity_render_bounding_box(
        &self,
        _: &dyn ClientHost,
        e: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        *e.bounds = [-2., -0.1, -2., 3., 1., 3.];
    }
    fn block_entity_submit(&self, h: &dyn ClientHost, e: &mut BlockEntitySubmitEvent<'_>) {
        if e.state.block().id(h) != ID {
            return;
        }
        let Some(m) = *MESH.lock().unwrap_or_else(|e| e.into_inner()) else {
            return;
        };
        let Some(f) = facing(e.state, h) else { return };
        let y = match f {
            "east" => 90.,
            "south" => 180.,
            "west" => 270.,
            _ => 0.,
        };
        e.draw.push();
        e.draw.rotate_about([0., 1., 0.], y, [0.5, 0., 0.5]);
        let mut drawn = e.draw.model(m[0], 0xffffffff).is_ok();
        if let Some(food) = decode(h, &e.entity.nbt) {
            for i in 0..3 {
                if food[i].is_some() {
                    drawn &= e.draw.model(m[i + 1], 0xffffffff).is_ok();
                }
            }
            let points = [
                [-0.6, -1.5, 0.0875],
                [0.15, -1.2, 0.0875],
                [0.55, -1.6, 0.0875],
                [-0.5, 1.65, 0.0875],
                [0.375, 1.575, 0.0875],
                [-0.05, 1.2, 0.25],
            ];
            for (i, [x, z, y]) in points.into_iter().enumerate() {
                if let Some(st) = &food[i + 3] {
                    e.draw.push();
                    e.draw.translate([0.5 - x, y, 0.5 + z]);
                    e.draw.rotate_about([1., 0., 0.], 90., [0.; 3]);
                    e.draw.scale([0.4; 3]);
                    let _ = e.draw.item(st, ItemDisplayContext::Fixed, None, 0);
                    // Do not freeze item animation or glint inside a retained buffer.
                    drawn = false;
                    e.draw.pop();
                }
            }
        }
        e.draw.pop();
        if drawn {
            e.draw.keep();
        }
    }
}
pub fn register(r: &mut dyn Registrar) {
    let i = r.item_key(BASKET);
    let _ = KEY.set(i);
    r.item_part(i, Basket);
    let kind = r
        .block_entity_type("picnic_mat")
        .blocks(&[ID, PART])
        .build();
    let _ = r.block_entity_part(&kind, Mat);
}
#[test]
fn source_offsets() {
    let c = [-16, 64, 15];
    let points: std::collections::HashSet<_> = OFFSETS
        .iter()
        .map(|d| {
            let q = offset(c, *d);
            assert_eq!(offset(q, [-d[0], -d[1]]), c);
            q
        })
        .collect();
    assert_eq!(points.len(), 24);
    assert!(!points.contains(&c));
    assert_eq!(
        OFFSETS
            .iter()
            .map(|d| name(*d))
            .collect::<std::collections::HashSet<_>>()
            .len(),
        24
    );
}

#[test]
fn nine_food_slots_preserve_components_and_counts() {
    use mod_api::prelude::ItemsHost;
    let mut h = mod_api::testing::FakeHost::new();
    let apple = Identifier::parse_namespaced("minecraft:apple").unwrap();
    let bread = Identifier::parse_namespaced("minecraft:bread").unwrap();
    let stone = Identifier::parse_namespaced("minecraft:stone").unwrap();
    let basket = Identifier::parse_namespaced(BASKET).unwrap();
    h.registries
        .resolve_items([apple.clone(), bread.clone(), stone.clone(), basket.clone()])
        .unwrap();
    for id in ["minecraft:apple", "minecraft:bread"] {
        h.registries.item_component(
            id,
            "minecraft:food",
            Tag::Compound([("nutrition".into(), Tag::Int(4))].into()),
        );
    }
    let a = ItemStack::new(h.item_key(&apple).unwrap(), 64).unwrap();
    let b = ItemStack::new(h.item_key(&bread).unwrap(), 64).unwrap();
    let mut f: Food = std::array::from_fn(|_| None);
    for _ in 0..8 {
        assert_eq!(insert(&h, &mut f, &a), 64);
    }
    let custom = items::tagged(&h, b.clone(), [("test".into(), Tag::Int(123))].into()).unwrap();
    assert_eq!(insert(&h, &mut f, &custom), 64);
    assert_eq!(insert(&h, &mut f, &b), 0);
    let encoded = encode(&h, &f).unwrap();
    assert_eq!(decode(&h, &encoded), Some(f.clone()));
    let _ = KEY.set(h.item_key(&basket).unwrap());
    let portable = stored_basket(encoded.clone()).unwrap();
    assert_eq!(decode(&h, &items::sub(&h, &portable)), Some(f.clone()));
    f[8] = None;
    assert_eq!(decode(&h, &encode(&h, &f).unwrap()), Some(f.clone()));
    assert_eq!(insert(&h, &mut f, &b), 64);
    assert_eq!(f.iter().flatten().map(ItemStack::count).sum::<u32>(), 576);
    let malicious = ItemStack::new(h.item_key(&stone).unwrap(), 1).unwrap();
    f[0] = Some(malicious);
    assert!(decode(&h, &encode(&h, &f).unwrap()).is_none());
}

pub fn reset() {
    BROKEN.lock().unwrap_or_else(|e| e.into_inner()).clear();
}
pub fn maintain(h: &mut dyn ServerHost, l: LevelRef) {
    let points = {
        let mut p = BROKEN.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::new();
        p.retain(|&(level, c)| {
            if level == l {
                out.push(c);
                false
            } else {
                true
            }
        });
        out
    };
    for c in points {
        if !loaded(h, l, c)
            || l.block(h, c).is_none_or(|b| b.id(h) != ID)
            || h.block_entity(l, c).is_none()
        {
            continue;
        }
        if !intact(h, l, c)
            || std::iter::once(c)
                .chain(OFFSETS.iter().map(|d| offset(c, *d)))
                .any(|q| {
                    l.block_face_sturdy(
                        h,
                        [q[0], q[1].saturating_sub(1), q[2]],
                        BlockFace::Up,
                        SupportType::Full,
                    ) != Some(true)
                })
        {
            let _ = l.destroy_block(h, c, false, None, false);
        }
    }
}

#[test]
fn picnic_one_food_and_full_displaced_hand_plan_preserve_exact_components() {
    use mod_api::prelude::ItemsHost;
    let mut h = mod_api::testing::FakeHost::new();
    let apple = Identifier::parse_namespaced("minecraft:apple").unwrap();
    let stone = Identifier::parse_namespaced("minecraft:stone").unwrap();
    h.registries
        .resolve_items([apple.clone(), stone.clone()])
        .unwrap();
    h.registries.item_component(
        "minecraft:apple",
        "minecraft:food",
        Tag::Compound([("nutrition".into(), Tag::Int(4))].into()),
    );
    let a = items::tagged(
        &h,
        ItemStack::new(h.item_key(&apple).unwrap(), 3).unwrap(),
        [("test".into(), Tag::Int(42))].into(),
    )
    .unwrap();
    let mut foods: Food = std::array::from_fn(|_| None);
    foods[2] = Some(a.clone());
    let mut wrong = a.clone();
    wrong.set_count(2).unwrap();
    assert!(extract_one(&mut foods, 2, &wrong).is_none());
    assert_eq!(foods[2], Some(a.clone()));
    let one = extract_one(&mut foods, 2, &a).unwrap();
    assert_eq!(one.count(), 1);
    assert!(ItemResource::of(&a).matches(&one));
    assert_eq!(foods[2].as_ref().unwrap().count(), 2);
    assert_eq!(insert(&h, &mut foods, &one), 1);
    assert_eq!(foods[2], Some(a));
    let held = ItemStack::new(h.item_key(&stone).unwrap(), 3).unwrap();
    let res = ItemResource::of(&held);
    let indices = inv::bag_indices(9).collect::<Vec<_>>();
    let mut bag: StackList<ItemResource> = Vec::new();
    bag.resize(indices.last().unwrap() + 1, None);
    for (i, &idx) in indices.iter().enumerate() {
        bag[idx] = Some((
            res.clone(),
            if i == 0 {
                63
            } else if i == 1 {
                62
            } else {
                64
            },
        ));
    }
    let (memory, stored) = BorrowedHand::plan(&h, &bag, &held).unwrap();
    assert_eq!(memory.slots.len(), 2);
    assert_eq!(inv::peek(&stored, indices[0]).unwrap().count(), 64);
    assert_eq!(inv::peek(&stored, indices[1]).unwrap().count(), 64);
    assert!(inv::storage_unchanged(
        &memory.restore(&h, &stored).unwrap(),
        &bag
    ));
    let mut tampered = stored.clone();
    tampered[indices[0]] = Some((res.clone(), 63));
    assert!(memory.restore(&h, &tampered).is_none());
    assert!(BorrowedHand::plan(&h, &stored, &held).is_none());
}
