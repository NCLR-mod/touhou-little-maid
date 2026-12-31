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
/// The original portable basket contains nine food slots. Use the native
/// held-item menu backing, not a copy of the food on a virtual menu. NCLR
/// excludes the standard container component from its bound-stack identity;
/// storing edits in custom_data would close the window on every transfer.
const BASKET_MENU: &str = "touhou_little_maid:picnic_basket";
fn container_id() -> ComponentId { ComponentId::new("minecraft:container").unwrap() }
fn container_food(h: &dyn Host, stack: &ItemStack) -> Option<Food> {
    let mut out: Food = std::array::from_fn(|_| None);
    let Some(raw) = ItemResource::of(stack).value(h, &container_id()) else { return Some(out) };
    let Tag::List(entries) = raw else { return None };
    if entries.len() > 9 { return None }
    for entry in entries {
        let Tag::Compound(data) = entry else { return None };
        let Some(Tag::Int(slot)) = data.get(&"slot".into()) else { return None };
        let i = usize::try_from(*slot).ok()?;
        if i >= 9 || out[i].is_some() { return None }
        let Some(Tag::Compound(raw)) = data.get(&"item".into()) else { return None };
        let s = ItemStack::from_nbt(h, raw)?;
        if !edible(h, &s) || s.item().id(h) == BASKET || s.count() == 0 || s.count() > cap(h, &s) { return None }
        out[i] = Some(s);
    }
    Some(out)
}
fn basket_food(h:&dyn Host,stack:&ItemStack)->Option<Food>{
    if stack.item().id(h)!=BASKET||stack.count()!=1{return None}
    let legacy=decode(h,&items::sub(h,stack))?;
    let modern=container_food(h,stack)?;
    // Refuse conflicting data, never merge two representations of the same contents.
    if legacy.iter().any(Option::is_some) && modern.iter().any(Option::is_some){return None}
    if legacy.iter().any(Option::is_some){Some(legacy)}else{Some(modern)}
}
fn container_value(h:&dyn Host,food:&Food)->Option<Tag>{
    let mut data=Vec::new();
    for (i,s) in food.iter().enumerate(){if let Some(s)=s{
        data.push(Tag::Compound([("slot".into(),Tag::Int(i as i32)),("item".into(),Tag::Compound(s.to_nbt(h)?))].into()));
    }}Some(Tag::List(data))
}
fn basket_write(h:&dyn Host,mut stack:ItemStack,food:&Food)->Option<ItemStack>{
    if stack.item().id(h)!=BASKET||stack.count()!=1{return None}
    let mut data=items::sub(h,&stack);
    if data.remove(&STORAGE.into()).is_some(){stack=items::tagged(h,stack,data)?;}
    let patch:Compound=[("minecraft:container".into(),container_value(h,food)?)].into();
    stack.apply_components(&patch).ok()?;
    (container_food(h,&stack).as_ref()==Some(food)).then_some(stack)
}
fn valid_basket_slot(h:&dyn Host,r:&ItemResource)->Option<u32>{
    let s=r.to_stack(1)?;
    if s.item().id(h)==BASKET||!edible(h,&s){return None}Some(cap(h,&s))
}
struct BasketHandler{place:ItemPlace}
impl BasketHandler {
 fn snapshot(&self,h:&mut dyn ServerHost)->Option<(ItemStack,Food)>{let s=self.place.stack(h)?;let data=basket_food(h,&s)?;Some((s,data))}
 fn replace(&self,h:&mut dyn ServerHost,tx:&Transaction,before:ItemStack,food:&Food)->bool{
  let Some(next)=basket_write(h,before.clone(),food)else{return false};
  if self.place.stack(h)!=Some(before){return false}
  self.place.edit(h,tx,|s|*s=next.clone()) && self.place.stack(h)==Some(next)
 }
}
impl ResourceHandler<ItemResource> for BasketHandler{
 fn size(&self,h:&mut dyn ServerHost)->usize{if self.snapshot(h).is_some(){9}else{0}}
 fn resource(&self,h:&mut dyn ServerHost,i:usize)->Option<ItemResource>{self.snapshot(h)?.1.get(i)?.as_ref().map(ItemResource::of)}
 fn amount(&self,h:&mut dyn ServerHost,i:usize)->u32{self.snapshot(h).and_then(|(_,f)|f.get(i)?.as_ref().map(ItemStack::count)).unwrap_or(0)}
 fn capacity(&self,h:&mut dyn ServerHost,i:usize,r:&ItemResource)->u32{if i>=9||self.snapshot(h).is_none(){0}else{valid_basket_slot(h,r).unwrap_or(0)}}
 fn insert(&self,h:&mut dyn ServerHost,tx:&Transaction,i:usize,r:&ItemResource,n:u32)->u32{
  let Some(limit)=valid_basket_slot(h,r)else{return 0};let Some((old,mut f))=self.snapshot(h)else{return 0};let Some(dest)=f.get_mut(i)else{return 0};
  let count=match dest{Some(s) if r.matches(s)=>s.count(),Some(_)=>return 0,None=>0};let went=n.min(limit.saturating_sub(count));if went==0{return 0}
  *dest=r.to_stack(count+went);if dest.is_none(){return 0}if self.replace(h,tx,old,&f){went}else{0}
 }
 fn extract(&self,h:&mut dyn ServerHost,tx:&Transaction,i:usize,r:&ItemResource,n:u32)->u32{
  let Some((old,mut f))=self.snapshot(h)else{return 0};let Some(dest)=f.get_mut(i)else{return 0};let Some(s)=dest.as_ref().filter(|s|r.matches(s))else{return 0};
  let amount=s.count().min(n);if amount==0{return 0}let left=s.count()-amount;*dest=if left==0{None}else{r.to_stack(left)};
  if left>0&&dest.is_none(){return 0}if self.replace(h,tx,old,&f){amount}else{0}
 }
}
struct BasketScreen;
#[mod_api::horizon_part]
impl MenuPart for BasketScreen{
 fn menu_screen(&self,_h:&dyn ClientHost,_e:&mut MenuScreenEvent<'_>)->Option<Screen>{Some(Screen{width:176.,height:131.,slots:(0..9).map(|i|Some(ScreenSlot{position:[8.+18.*i as f32,18.],no_item_icon:None})).collect(),inventory_x:8.,inventory_y:49.,..Default::default()})}
}
fn open_basket(h:&mut dyn ServerHost,event:&UseItemEvent<'_>)->Option<InteractionResult>{
 if event.hand!=Hand::Main{return Some(InteractionResult::Pass)}
 let p=h.player(event.player)?;if p.is_fake(h)!=Some(false)||p.is_spectator(h)!=Some(false){return Some(InteractionResult::Fail)}
 let place=ItemPlace::Strict(Box::new(ItemPlace::PlayerHand{player:p.uuid(),hand:Hand::Main}));let stack=place.stack(h)?;
 let Some(food)=basket_food(h,&stack)else{return Some(InteractionResult::Fail)};
 // Normalize old saves before the native menu captures identity. From now on
 // each write touches only minecraft:container, which the engine excludes.
 let Some(next)=basket_write(h,stack.clone(),&food)else{return Some(InteractionResult::Fail)};
 if next!=stack && h.transaction(|h,tx|{if place.stack(h)!=Some(stack.clone())||!place.edit(h,tx,|s|*s=next.clone()){return Err(())}Ok::<(),()>(())}).is_err(){return Some(InteractionResult::Fail)}
 let menu=h.menu_keys().into_iter().find(|key|key.id(h)==BASKET_MENU)?;
 if let Ok(Some(window))=p.open_mod_menu(h,menu,Text::literal("野餐篮"),vec![],None,MenuReplace::CloseFirst){
    let slots=(0..9).map(|slot|MenuSlotPlace::HeldItem{hand:Hand::Main,slot}).collect();
    if p.back_mod_menu_slots(h,window,slots).is_ok(){return Some(InteractionResult::SuccessServer)}
    h.close_menu(p.uuid());
 }
 Some(InteractionResult::Fail)
}
#[test]
fn portable_basket_native_backing_migrates_and_transactions_preserve_food(){
 use mod_api::prelude::ItemsHost;
 let mut h=mod_api::testing::FakeHost::new();
 let basket=Identifier::parse_namespaced(BASKET).unwrap();let apple=Identifier::parse_namespaced("minecraft:apple").unwrap();let stone=Identifier::parse_namespaced("minecraft:stone").unwrap();
 h.registries.resolve_items([basket.clone(),apple.clone(),stone.clone()]).unwrap();
 h.registries.item_component("minecraft:apple","minecraft:food",Tag::Compound([("nutrition".into(),Tag::Int(4))].into()));
 let a=items::tagged(&h,ItemStack::new(h.item_key(&apple).unwrap(),5).unwrap(),[("test".into(),Tag::Int(42))].into()).unwrap();let mut food:Food=std::array::from_fn(|_|None);food[2]=Some(a.clone());
 let mut d=encode(&h,&food).unwrap();d.insert("unrelated".into(),Tag::Int(55));let prior=items::tagged(&h,ItemStack::of(h.item_key(&basket).unwrap()),d).unwrap();let migrated=basket_write(&h,prior.clone(),&food).unwrap();
 assert_eq!(basket_food(&h,&prior),Some(food.clone()));assert_eq!(basket_food(&h,&migrated),Some(food.clone()));assert!(items::sub(&h,&migrated).get(&STORAGE.into()).is_none());assert_eq!(items::sub(&h,&migrated).get(&"unrelated".into()),Some(&Tag::Int(55)));
 h.join(221,1).slots.insert(0,migrated.clone());let place=ItemPlace::Strict(Box::new(ItemPlace::PlayerHand{player:221,hand:Hand::Main}));let handler=BasketHandler{place:place.clone()};let res=ItemResource::of(&a);let rock=ItemResource::of(&ItemStack::of(h.item_key(&stone).unwrap()));
 assert_eq!(handler.size(&mut h),9);assert_eq!(handler.capacity(&mut h,0,&rock),0);assert_eq!(handler.capacity(&mut h,9,&res),0);
 assert!(h.transaction(|h,tx|{assert_eq!(handler.insert(h,tx,0,&res,5),5);assert_eq!(handler.extract(h,tx,2,&res,2),2);Err::<(),()>(())}).is_err());assert_eq!(place.stack(&mut h),Some(migrated));
 assert!(h.transaction(|h,tx|{assert_eq!(handler.insert(h,tx,0,&rock,1),0);assert_eq!(handler.insert(h,tx,0,&res,4),4);assert_eq!(handler.extract(h,tx,2,&res,2),2);Ok::<(),()>(())}).is_ok());
 let got=place.stack(&mut h).unwrap();let f=basket_food(&h,&got).unwrap();assert_eq!(f[0].as_ref().unwrap().count(),4);assert_eq!(f[2].as_ref().unwrap().count(),3);assert!(res.matches(f[0].as_ref().unwrap()));assert!(res.matches(f[2].as_ref().unwrap()));assert_eq!(decode(&h,&encode(&h,&f).unwrap()),Some(f));
}

// Original ClientItemContainerTooltip: occupied stacks only, in slot order.
const EMPTY_TIP: &str = "tooltips.touhou_little_maid.item_container.empty";
fn preview_size(food:&Food,empty_width:f32)->[f32;2] {
    let count=food.iter().flatten().count();
    if count==0 {[empty_width.max(1.),10.]} else {[count as f32*20.,20.]}
}
fn preview_items(d:&mut dyn DrawContext,food:&Food,origin:[f32;2],empty:&str) {
    if food.iter().all(Option::is_none) {
        d.text(empty,origin,0xffaaaaaa,true);
        return
    }
    for (i,stack) in food.iter().flatten().enumerate() {
        let x=origin[0]+20.*i as f32;
        if d.item_stack(stack,[x,origin[1]],16.) && stack.count()>1 {
            let label=stack.count().to_string();
            let w=d.text_width(&label);
            d.text(&label,[x+16.-w,origin[1]+8.],0xffffffff,true);
        }
    }
}
// Source PicnicMatRender adds count / 10 copies after the base food item.
fn pile_extra(count:u32)->u32 { count.min(99)/10 }
fn pile_step(i:u32)->([f32;3],f32) {
    let a=i as f64;
    // Existing mat item's adapted fixed pose flips the source X axis; keep
    // the corresponding local offset/turn, and the source's -0.07 local Z.
    ([(-a.sin()*0.05) as f32,(a.cos()*0.03) as f32,-0.07],(a.cos()*60.) as f32)
}
pub struct Basket;
#[mod_api::horizon_part]
impl ItemPart for Basket {
    fn tooltip_component(&self,h:&dyn ClientHost,e:&mut TooltipComponentEvent<'_>)->Option<[f32;2]> {
        let food=basket_food(h,e.stack)?;
        let tip=Text::translate(EMPTY_TIP,vec![]);
        let w=if food.iter().all(Option::is_none) {h.text_width(&tip).ok()? as f32} else {0.};
        Some(preview_size(&food,w))
    }
    fn tooltip_component_draw(&self,h:&dyn ClientHost,e:&mut TooltipComponentDrawEvent<'_>) {
        let Some(food)=basket_food(h,e.stack) else {return};
        let empty=if food.iter().all(Option::is_none) {
            h.text_string(&Text::translate(EMPTY_TIP,vec![])).unwrap_or_default()
        } else {String::new()};
        preview_items(e.draw,&food,e.origin,&empty);
    }
    fn use_item(&self, side:HostSide<'_>, e:&mut UseItemEvent<'_>)->Option<InteractionResult>{match side{HostSide::Server(h)=>open_basket(h,e),HostSide::Client(_)=>if e.hand==Hand::Main{Some(InteractionResult::Success)}else{Some(InteractionResult::Pass)}}}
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
        let food = basket_food(h, e.stack)?;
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
                    for k in 0..pile_extra(st.count()) {
                        let (shift,angle)=pile_step(k);
                        e.draw.translate(shift);
                        e.draw.rotate_about([0.,0.,1.],angle,[0.;3]);
                        let _=e.draw.item(st,ItemDisplayContext::Fixed,None,0);
                    }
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
    r.item_capability(&ITEM_ITEMS,BASKET,|h,at| { let stack=at.stack(h)?;basket_food(h,&stack)?;Some(Box::new(BasketHandler{place:at.clone()})) });
    r.menu_part(BASKET_MENU,BasketScreen);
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

#[test]
fn original_basket_preview_order_counts_and_mat_piles() {
    use mod_api::prelude::ItemsHost;
    #[derive(Default)]
    struct Recorder{items:Vec<(ItemStack,[f32;2],f32)>,texts:Vec<(String,[f32;2],u32)>}
    impl DrawContext for Recorder {
        fn item_stack(&mut self,s:&ItemStack,at:[f32;2],size:f32)->bool{self.items.push((s.clone(),at,size));true}
        fn text(&mut self,s:&str,at:[f32;2],color:u32,_:bool){self.texts.push((s.to_owned(),at,color));}
        fn text_width(&self,s:&str)->f32{s.len() as f32*6.}
    }
    let mut h=mod_api::testing::FakeHost::new();
    let basket=Identifier::parse_namespaced(BASKET).unwrap();
    let apple=Identifier::parse_namespaced("minecraft:apple").unwrap();
    let bread=Identifier::parse_namespaced("minecraft:bread").unwrap();
    h.registries.resolve_items([basket.clone(),apple.clone(),bread.clone()]).unwrap();
    for id in ["minecraft:apple","minecraft:bread"]{
        h.registries.item_component(id,"minecraft:food",Tag::Compound([("nutrition".into(),Tag::Int(4))].into()));
    }
    let mut food:Food=std::array::from_fn(|_|None);
    let mut d=Recorder::default();
    assert_eq!(preview_size(&food,30.),[30.,10.]);
    preview_items(&mut d,&food,[3.,7.],"Empty");
    assert_eq!(d.texts,vec![("Empty".into(),[3.,7.],0xffaaaaaa)]);
    let a=ItemStack::new(h.item_key(&apple).unwrap(),12).unwrap();
    let b=ItemStack::of(h.item_key(&bread).unwrap());
    food[2]=Some(a.clone());food[7]=Some(b.clone());
    let modern=basket_write(&h,ItemStack::of(h.item_key(&basket).unwrap()),&food).unwrap();
    let decoded=basket_food(&h,&modern).unwrap();
    assert_eq!(preview_size(&decoded,30.),[40.,20.]);
    let mut d=Recorder::default();
    preview_items(&mut d,&decoded,[3.,7.],"Empty");
    assert_eq!(d.items,vec![(a,[3.,7.],16.),(b,[23.,7.],16.)]);
    assert_eq!(d.texts,vec![("12".into(),[7.,15.],0xffffffff)]);
    assert_eq!([1,9,10,19,20,64,99].map(pile_extra),[0,0,1,1,2,6,9]);
    assert_eq!(pile_step(0),([-0.,0.03,-0.07],60.));
}
