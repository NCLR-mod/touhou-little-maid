//! Server-authoritative maid storage and equipment. Menu slots only mirror storage.
use mod_api::*;
use super::{ui,waiting};
pub const EQ:[EquipmentSlot;6]=[EquipmentSlot::Head,EquipmentSlot::Chest,EquipmentSlot::Legs,EquipmentSlot::Feet,EquipmentSlot::MainHand,EquipmentSlot::OffHand];
pub const BACKPACK:usize=42;
pub const FOLLOW:usize=43;
pub const STAND_SLOT:usize=44;
pub const SIT:usize=45;
pub const VOICE:usize=46;
pub const STATUS:usize=47;
pub const ROWS:u8=6;
pub const CONTAINER:usize=54;
pub const PACK_INDEX:usize=36;
// Preserve existing saved slots exactly: 0..36 storage, 36 pack,
// 37..67 accessories, 200+ device slots. Nine additional storage slots
// use previously unused 100..109, so no movement or data migration is needed.
pub const EXTRA_BAG_START:usize=100;
pub const BASE_BAG:usize=9;
pub const MAX_BAG:usize=45;
// Original device inventory indices 6..17, in two rows. These are real
// existing attachment slots, not a separate inventory. The wire uses a
// reserved SWAP range beyond the 25 board-game slots.
pub const DEVICE_BAG_START:usize=25;
pub const DEVICE_BAG_COUNT:usize=12;
pub fn device_bag_slots()->std::ops::Range<usize>{DEVICE_BAG_START..DEVICE_BAG_START+DEVICE_BAG_COUNT}
fn device_bag_index(view:usize,actual:usize,slot:usize,cap:usize)->Option<usize>{
 if !matches!(view,1..=3)||view!=actual||!device_bag_slots().contains(&slot){return None}
 let logical=6+slot-DEVICE_BAG_START;
 (logical<cap).then(||bag_index(logical))
}
pub fn device_bag_button(view:usize,right:bool)->Option<u8>{
 match view{1=>Some(4+u8::from(right)),2=>Some(u8::from(right)),3=>Some(2+u8::from(right)),_=>None}
}
pub fn device_bag_wire(view:usize,mode:i32,slot:usize,button:i32)->Option<bool>{
 if mode!=2||!device_bag_slots().contains(&slot){return None}
 if Some(button)==device_bag_button(view,false).map(i32::from){Some(false)}
 else if Some(button)==device_bag_button(view,true).map(i32::from){Some(true)}else{None}
}
pub fn device_kind_id(id:&str)->usize{
 match id{"touhou_little_maid:crafting_table_backpack"=>1,"touhou_little_maid:furnace_backpack"=>2,"touhou_little_maid:tank_backpack"=>3,_=>0}
}
fn device_from_bag(host:&dyn Host,data:&StackList<ItemResource>)->usize{
 peek(data,PACK_INDEX).map_or(0,|p|device_kind_id(&p.item().id(host)))
}
fn device_bag_snapshot(host:&dyn Host,data:&StackList<ItemResource>,view:usize,out:&mut [Option<ItemStack>]){
 let actual=device_from_bag(host,data);
 let cap=local_capacity(host,data);
 for i in device_bag_slots(){out[i]=device_bag_index(view,actual,i,cap).and_then(|j|peek(data,j))}
}
pub fn bag_index(logical:usize)->usize {if logical<36{logical}else{EXTRA_BAG_START+logical-36}}
pub fn bag_indices(cap:usize)->impl Iterator<Item=usize>{(0..cap.min(MAX_BAG)).map(bag_index)}
pub fn bag_offset(cap:usize,page:usize)->usize{if cap>36&&page>0{36}else{0}}

const BAUBLE_INDEX:usize=37;
pub const BAUBLE_COUNT:usize=30;
pub fn favor_level(points:i32)->usize {match points.clamp(0,384) {0..=63=>0,64..=191=>1,192..=383=>2,_=>3}}
pub fn bauble_limit(points:i32)->usize {match favor_level(points){0|1=>10,2=>20,_=>30}}
pub fn favor(host:&mut dyn ServerHost,id:u32)->i32 {FAVOR.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or(0)}
pub fn status_data(host:&dyn Host,stack:&ItemStack,key:&str)->Option<i32>{
 let Tag::Compound(data)=ItemResource::of(stack).value(host,&ComponentId::new("minecraft:custom_data")?)? else{return None};
 match data.get(&key.into())?{Tag::Int(n)=>Some(*n),_=>None}
}
// Resolve every stored item through the live Host registry, not the process-
// local ITEM_STACKS registration table (in a WASM guest it can omit ordinary
// vanilla items). Keep the exact existing attachment name and saved NBT shape.
static RAW_BAG:AttachmentType<Compound>=AttachmentType{namespace:"touhou_little_maid",name:"maid_storage",default:Compound::new,codec:Some(AttachmentCodec{encode:|d|Ok(d.clone()),decode:|d|Ok(d.clone())}),copy_on_death:false,sync:false};
pub struct BagStorage;
pub static BAG:BagStorage=BagStorage;
pub fn encode_bag(h:&dyn Host,data:&StackList<ItemResource>)->Result<Compound,AttachmentError>{
 if data.len()>4096{return Err(AttachmentError::Encode)}
 let mut stacks=Vec::new();
 for (i,entry) in data.iter().enumerate(){
  let Some((r,n))=entry else{continue};
  let stack=r.to_stack(*n).ok_or(AttachmentError::Encode)?;
  let mut saved=stack.to_nbt(h).ok_or(AttachmentError::Encode)?;
  saved.insert("Slot".into(),Tag::Int(i as i32));
  stacks.push(Tag::Compound(saved));
 }
 Ok([("stacks".into(),Tag::List(stacks))].into())
}
pub fn decode_bag(h:&dyn Host,saved:&Compound)->Result<StackList<ItemResource>,AttachmentError>{
 let mut out=Vec::new();
 let Some(Tag::List(stacks))=saved.get(&"stacks".into())else{return Ok(out)};
 for tag in stacks{
  let Tag::Compound(entry)=tag else{return Err(AttachmentError::Decode)};
  let Some(Tag::Int(i))=entry.get(&"Slot".into())else{return Err(AttachmentError::Decode)};
  if !(0..4096).contains(i){return Err(AttachmentError::Decode)}
  let i=*i as usize;
  // Legacy crafting result was only a recipe preview, never an owned item.
  if i==super::maid_craft::OUT{continue}
  let stack=ItemStack::from_nbt(h,entry).ok_or(AttachmentError::Decode)?;
  if out.len()<=i{out.resize(i+1,None)}
  if out[i].is_some(){return Err(AttachmentError::Decode)}
  out[i]=Some((ItemResource::of(&stack),stack.count()));
 }
 Ok(out)
}
impl BagStorage{
 pub fn get_existing(&self,h:&mut dyn ServerHost,holder:Holder)->Result<Option<StackList<ItemResource>>,AttachmentError>{
  RAW_BAG.get_existing(h,holder)?.map(|d|decode_bag(h,&d)).transpose()
 }
 pub fn set(&self,h:&mut dyn ServerHost,holder:Holder,data:StackList<ItemResource>)->Result<(),AttachmentError>{
  let saved=encode_bag(h,&data)?;RAW_BAG.set(h,holder,saved)?;super::maid_backpack_render::equipped(h,holder,peek(&data,PACK_INDEX).as_ref(),peek(&data,super::maid_backpack_render::BACK_ITEM_SLOT).as_ref());Ok(())
 }
 // Device pages cannot resolve the equipped pack or the displayed back item.
 // Persist the same bag record without redundant visual sync on every slot click.
 fn set_device_contents(&self,h:&mut dyn ServerHost,holder:Holder,data:&StackList<ItemResource>)->Result<(),AttachmentError>{
  let saved=encode_bag(h,data)?;RAW_BAG.set(h,holder,saved)
 }
 pub fn remove(&self,h:&mut dyn ServerHost,holder:Holder)->Result<(),AttachmentError>{RAW_BAG.remove(h,holder)?;super::maid_backpack_render::equipped(h,holder,None,None);Ok(())}
}

pub static STAND:AttachmentType<bool>=AttachmentType{namespace:"touhou_little_maid",name:"standing",default:||false,codec:Some(AttachmentCodec{encode:|v|Ok([("standing".into(),Tag::Byte(i8::from(*v)))].into()),decode:|d|match d.get(&"standing".into()){Some(Tag::Byte(v))=>Ok(*v!=0),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:false};
pub static HOME:AttachmentType<Compound>=AttachmentType{namespace:"touhou_little_maid",name:"home",default:Compound::new,codec:Some(AttachmentCodec{encode:|d|Ok(d.clone()),decode:|d|Ok(d.clone())}),copy_on_death:false,sync:false};
pub static PICKUP:AttachmentType<bool>=AttachmentType{namespace:"touhou_little_maid",name:"pickup",default:||true,codec:Some(AttachmentCodec{encode:|v|Ok([("pickup".into(),Tag::Byte(i8::from(*v)))].into()),decode:|d|match d.get(&"pickup".into()){Some(Tag::Byte(v))=>Ok(*v!=0),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:false};
pub fn pickup(h:&mut dyn ServerHost,id:u32)->bool{PICKUP.get_existing(h,Holder::Entity(id)).ok().flatten().unwrap_or(true)}
use super::maid_experience_plan::{self as xp,PickType,OrbChange};
pub static PICKUP_TYPE:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"pickup_type",default:||2,codec:Some(AttachmentCodec{encode:|v|xp::PickType::decode(*v).map(|_|[("mode".into(),Tag::Int(*v))].into()).ok_or(AttachmentError::Encode),decode:|d|match d.get(&"mode".into()){Some(Tag::Int(v)) if xp::PickType::decode(*v).is_some()=>Ok(*v),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:false};
pub static MAID_XP:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"maid_experience",default:||0,codec:Some(AttachmentCodec{encode:|v|if (0..=xp::XP_LIMIT).contains(v){Ok([("xp".into(),Tag::Int(*v))].into())}else{Err(AttachmentError::Encode)},decode:|d|match d.get(&"xp".into()){Some(Tag::Int(v)) if (0..=xp::XP_LIMIT).contains(v)=>Ok(*v),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:false};
pub fn pickup_mode(h:&mut dyn ServerHost,id:u32)->Option<PickType>{PickType::decode(PICKUP_TYPE.get_existing(h,Holder::Entity(id)).ok()?.unwrap_or(2))}
pub fn pickup_items(h:&mut dyn ServerHost,id:u32)->bool{pickup(h,id)&&pickup_mode(h,id).is_some_and(PickType::items)}
pub fn pickup_xp(h:&mut dyn ServerHost,id:u32)->bool{pickup(h,id)&&pickup_mode(h,id).is_some_and(PickType::experience)}
pub fn experience(h:&mut dyn ServerHost,id:u32)->Option<i32>{Some(MAID_XP.get_existing(h,Holder::Entity(id)).ok()?.unwrap_or(0))}
pub fn cycle_pickup(h:&mut dyn ServerHost,id:u32)->Option<PickType>{let next=pickup_mode(h,id)?.next(false);PICKUP_TYPE.set(h,Holder::Entity(id),next.encode()).ok()?;Some(next)}
// Source MaidConfigManager: rideable defaults true, persisted per maid.
pub static RIDEABLE:AttachmentType<bool>=AttachmentType{namespace:"touhou_little_maid",name:"rideable",default:||true,codec:Some(AttachmentCodec{encode:|v|Ok([("rideable".into(),Tag::Byte(i8::from(*v)))].into()),decode:|d|match d.get(&"rideable".into()){Some(Tag::Byte(v))=>Ok(*v!=0),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:false};
pub fn rideable(h:&mut dyn ServerHost,id:u32)->bool{RIDEABLE.get_existing(h,Holder::Entity(id)).is_ok_and(|v|v.unwrap_or(true))}
pub fn toggle_rideable(h:&mut dyn ServerHost,id:u32)->Option<bool>{
 let n=!RIDEABLE.get_existing(h,Holder::Entity(id)).ok()?.unwrap_or(true);
 RIDEABLE.set(h,Holder::Entity(id),n).ok()?;Some(n)
}
pub fn home(h:&mut dyn ServerHost,e:EntityRef)->Option<[f64;3]>{
 let d=HOME.get_existing(h,Holder::Entity(e.id())).ok().flatten()?;
 if super::maid_items::str_tag(&d,"dimension")!=e.level(h).and_then(|l|l.dimension().id(h)){return None}
 Some(["x","y","z"].map(|k|super::maid_items::int_tag(&d,k).unwrap_or(0) as f64+0.5))
}
pub fn toggle_home(h:&mut dyn ServerHost,e:EntityRef)->bool{
 let holder=Holder::Entity(e.id());if home(h,e).is_some(){let _=HOME.set(h,holder,Compound::new());return false}
 let (Some(p),Some(dim))=(e.block_position(h),e.level(h).and_then(|l|l.dimension().id(h)))else{return false};
 let d=[("dimension".into(),Tag::String(dim.as_str().into())),("x".into(),Tag::Int(p[0])),("y".into(),Tag::Int(p[1])),("z".into(),Tag::Int(p[2]))].into();
 HOME.set(h,holder,d).is_ok()
}
pub fn home_allows(home:Option<[f64;3]>,p:[f64;3])->bool{home.is_none_or(|a|(0..3).map(|i|(p[i]-a[i]).powi(2)).sum::<f64>()<=256.)}
pub fn standing(host:&mut dyn ServerHost,id:u32)->bool{STAND.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or(false)}
fn storage_capacity(host:&dyn Host,stack:&ItemStack)->usize{
 for (name,n) in [("touhou_little_maid:maid_backpack_small",21),("touhou_little_maid:maid_backpack_middle",33),("touhou_little_maid:maid_backpack_big",45),("touhou_little_maid:crafting_table_backpack",27),("touhou_little_maid:furnace_backpack",27),("touhou_little_maid:tank_backpack",18),("touhou_little_maid:ender_chest_backpack",9)] {if stack.item().id(host)==name{return n;}} 0
}
/// Ender backpacks expose the owning player's 27-slot ender chest.
fn is_ender_pack(host:&dyn Host,stack:&ItemStack)->bool {
 stack.item().id(host)=="touhou_little_maid:ender_chest_backpack"
}
pub fn capacity(host:&dyn Host,stack:&ItemStack)->usize {
 if is_ender_pack(host,stack){36}else{storage_capacity(host,stack)}
}
pub fn local_capacity(host:&dyn Host,data:&StackList<ItemResource>)->usize{
 peek(data,PACK_INDEX).as_ref().map_or(BASE_BAG,|s|storage_capacity(host,s).max(BASE_BAG))
}
fn ender_slot(host:&dyn ServerHost,uuid:u128,i:usize)->Option<ItemStack> {
 let player=host.player(uuid)?;
 player.ender_chest(host)?.into_iter().find(|(slot,_)|*slot as usize==i).map(|(_,s)|s)
}
pub fn storage(host:&mut dyn ServerHost,id:u32)->Result<StackList<ItemResource>,AttachmentError>{
 Ok(BAG.get_existing(host,Holder::Entity(id))?.unwrap_or_default())
}
pub fn peek(data:&StackList<ItemResource>,idx:usize)->Option<ItemStack>{let (r,c)=data.get(idx)?.as_ref()?;r.to_stack(*c)}
fn control(host:&dyn Host,item:&str,label:&str)->Option<ItemStack>{
 let mut stack=ItemStack::of(host.item_key(&Identifier::parse_namespaced(item)?)?);
 let name:Compound=[("translate".into(),Tag::String(format!("nclr.touhou_little_maid.{label}").as_str().into()))].into();
 let _=stack.set_components([("minecraft:custom_name".into(),Tag::Compound(name))].into());
 Some(stack)
}
/// 装备中的背包对应的专用界面：1 工作台、2 熔炉、3 水箱，0 没有。
pub fn device(host:&mut dyn ServerHost,id:u32)->usize{
 let Ok(data)=storage(host,id) else {return 0};
 device_from_bag(host,&data)
}
pub fn items(host:&mut dyn ServerHost,e:EntityRef,owner:u128,page:usize,bag_page:usize,selected:Option<usize>,view:usize)->Vec<Option<ItemStack>>{
 let mut out=vec![None;CONTAINER];let id=e.id();
 if let Some(l)=host.living(e){for (i,slot) in EQ.iter().enumerate(){out[i]=l.equipment(host,*slot);}}
 if let Ok(data)=storage(host,id){
   out[BACKPACK]=peek(&data,PACK_INDEX);
   let pack=peek(&data,PACK_INDEX);
   let cap=pack.as_ref().map_or(9,|s|capacity(host,s));
   let ender=pack.as_ref().is_some_and(|s|is_ender_pack(host,s));
   let offset=bag_offset(cap,bag_page);
   for i in 0..(cap-offset).min(36){
    let logical=offset+i;
    out[6+i]=if ender&&logical>=BASE_BAG{ender_slot(host,owner,logical-BASE_BAG)}else{peek(&data,bag_index(logical))};
   }
   for i in 0..6{let n=page*6+i;if n<bauble_limit(favor(host,id)){out[48+i]=peek(&data,BAUBLE_INDEX+n);}}
 }
 
 let sit=waiting(host,id);let stand=standing(host,id);
 out[FOLLOW]=control(host,"minecraft:feather",if !sit&&!stand{"follow_selected"}else{"follow"});
 out[STAND_SLOT]=control(host,"minecraft:armor_stand",if stand{"stand_selected"}else{"stand"});
 out[SIT]=control(host,"minecraft:red_bed",if sit{"sit_selected"}else{"sit"});
 out[VOICE]=control(host,"minecraft:note_block","preview");
 let attack=attacking(host,id);
 out[STATUS]=control(host,if sit{"minecraft:red_bed"}else if stand{"minecraft:armor_stand"}else if attack{"minecraft:iron_sword"}else{"minecraft:feather"},"current_mode");
 let bag_capacity=out[BACKPACK].as_ref().map_or(9,|s|capacity(host,s));
 if let Some(s)=out[STATUS].as_mut(){
  let points=favor(host,id);
  let work=work_mode(host,id);
  let mut data:Compound=[("work".into(),Tag::Int(work as i32)),("favor".into(),Tag::Int(points)),("page".into(),Tag::Int(page as i32)),("selected".into(),Tag::Int(selected.map_or(-1,|i|i as i32)))].into();
  data.insert("view".into(),Tag::Int(view as i32));
  data.insert("bag_page".into(),Tag::Int(bag_page as i32));
  data.insert("armor".into(),Tag::Int(sync_armor(host,e)));
  data.insert("bag_capacity".into(),Tag::Int(bag_capacity as i32));
  data.insert("shift".into(),Tag::Int(super::maid_schedule::chosen(host,id)));
  data.insert("home".into(),Tag::Int(home(host,e).is_some() as i32));data.insert("pickup".into(),Tag::Int(pickup(host,id) as i32));data.insert("pickup_type".into(),Tag::Int(pickup_mode(host,id).unwrap_or_default().encode()));data.insert("xp".into(),Tag::Int(experience(host,id).unwrap_or(0)));data.insert("rideable".into(),Tag::Int(rideable(host,id) as i32));
  if work==21 {let (board,wins,pending,latest)=super::maid_board::snapshot(host,id);data.insert("board".into(),Tag::String(board.as_str().into()));data.insert("board_wins".into(),Tag::Int(wins));data.insert("board_pending".into(),Tag::Int(i32::from(pending)));data.insert("board_latest".into(),Tag::Int(latest));}
  if view==2 {let lv=e.level(host);let (p,f)=super::maid_oven::status(host,id,lv);data.insert("prog".into(),Tag::Int(p));data.insert("flame".into(),Tag::Int(f));}
  if view==3 {data.insert("water".into(),Tag::Int(super::maid_tank::water(host,id)));data.insert("cap".into(),Tag::Int(super::maid_tank::CAP));}
  let config=super::maid_subconfig::read(host,id).unwrap_or_default();
  data.insert("chat_bubble".into(),Tag::Int(i32::from(config.chat)));
  data.insert("show_backpack".into(),Tag::Int(i32::from(config.backpack)));
  data.insert("show_back_item".into(),Tag::Int(i32::from(config.back_item)));
  data.insert("sound_frequency".into(),Tag::Int(i32::from(config.sound)*10));
  let _=s.set_components([("minecraft:custom_data".into(),Tag::Compound(data))].into());
 }
 if view==1 {
  // 工作台页：0..8 合成格、9 结果、42 返回、43 清空。
  let data=storage(host,id).unwrap_or_default();
  for i in 0..9{out[i]=peek(&data,super::maid_craft::GRID+i);}
  if let Some(level)=e.level(host) {
   if let Some(m)=super::maid_craft::matched(host,level,&data){out[9]=Some(m.output);}
  }
  for i in 10..42{out[i]=None;}
  device_bag_snapshot(host,&data,view,&mut out);
  out[BACKPACK]=control(host,"minecraft:crafting_table","craft_back");
  out[FOLLOW]=control(host,"minecraft:barrier","craft_clear");
  out[STAND_SLOT]=None;out[SIT]=None;out[VOICE]=None;
 }
 if view==2 {
  // 熔炉页：0 输入、1 燃料、2 产出；42 返回。
  let data=storage(host,id).unwrap_or_default();
  out[0]=peek(&data,super::maid_oven::INPUT);
  out[1]=peek(&data,super::maid_oven::FUEL);
  out[2]=peek(&data,super::maid_oven::OUT);
  for i in 3..42{out[i]=None;}
  device_bag_snapshot(host,&data,view,&mut out);
  out[BACKPACK]=control(host,"minecraft:furnace","furnace_back");
  out[FOLLOW]=None;out[STAND_SLOT]=None;out[SIT]=None;out[VOICE]=None;
 }
 if view==3 {
  // 水箱页：不占用任何槽，只显示水量；42 返回。
  for i in 0..42{out[i]=None;}
  if let Ok(data)=storage(host,id){device_bag_snapshot(host,&data,view,&mut out);}
  out[BACKPACK]=control(host,"minecraft:water_bucket","tank_back");
  out[FOLLOW]=None;out[STAND_SLOT]=None;out[SIT]=None;out[VOICE]=None;
 }
 if view==super::maid_subconfig::VIEW {
  for i in 0..CONTAINER{if i!=STATUS{out[i]=None;}}
  out[BACKPACK]=control(host,"minecraft:barrier","config_back");
  out[super::maid_subconfig::COMMAND_SLOT]=control(host,"minecraft:feather","config_control");
 }
 out
}
#[derive(Clone)]
enum Slot{Place(ItemPlace),Bag(usize),Ender(u128,usize)}
fn slot(uuid:u128,id:u32,i:usize,cap:usize,ender:bool,page:usize,bag_page:usize,limit:usize,view:usize,actual:usize)->Option<Slot>{
 if view!=0&&view!=actual{return None}
 if let Some(j)=device_bag_index(view,actual,i,cap){return Some(Slot::Bag(j))}
 match i{
  0..=8 if view==1=>Some(Slot::Bag(super::maid_craft::GRID+i)),
  0..=2 if view==2=>Some(Slot::Bag([super::maid_oven::INPUT,super::maid_oven::FUEL,super::maid_oven::OUT][i])),
  54..=80=>Some(Slot::Place(ItemPlace::PlayerSlot{player:uuid,slot:(i-54+9) as i32})),
  81..=89=>Some(Slot::Place(ItemPlace::PlayerSlot{player:uuid,slot:(i-81) as i32})),
  _ if view!=0=>None,
 0..=5=>Some(Slot::Place(ItemPlace::Equipment{entity:id,slot:EQ[i]})),
 6..=41 if i-6+bag_offset(cap,bag_page)<cap=>{let logical=i-6+bag_offset(cap,bag_page);Some(if ender&&logical>=BASE_BAG{Slot::Ender(uuid,logical-BASE_BAG)}else{Slot::Bag(bag_index(logical))})},
 BACKPACK=>Some(Slot::Bag(PACK_INDEX)),
 48..=53 if page*6+i-48<limit=>Some(Slot::Bag(BAUBLE_INDEX+page*6+i-48)),
 _=>None
 }
}
fn read(host:&mut dyn ServerHost,data:&StackList<ItemResource>,s:&Slot)->Option<ItemStack>{match s{Slot::Place(ItemPlace::PlayerSlot{player,slot})=>player_slot(host,*player,*slot),Slot::Place(p)=>p.stack(host),Slot::Bag(i)=>peek(data,*i),Slot::Ender(uuid,i)=>ender_slot(host,*uuid,*i)}}
fn same(a:&Option<ItemStack>,b:&Option<ItemStack>)->bool{match(a,b){(None,None)=>true,(Some(a),Some(b))=>a.count()==b.count()&&ItemResource::of(a).matches(b),_=>false}}
fn write(host:&mut dyn ServerHost,tx:&Transaction,data:&mut StackList<ItemResource>,s:&Slot,old:&Option<ItemStack>,new:&Option<ItemStack>)->Result<(),()>{
 match s{
 Slot::Bag(i)=>{if !same(&peek(data,*i),old){return Err(())}if data.len()<=*i{data.resize(*i+1,None);}data[*i]=new.as_ref().map(|s|(ItemResource::of(s),s.count()));}
 Slot::Ender(uuid,i)=>{
  let player=host.player(*uuid).ok_or(())?;
  if !same(&ender_slot(host,*uuid,*i),old){return Err(())}
  player.set_ender_chest_slot(host,*i as u32,new.clone()).map_err(|_|())?;
 }
 Slot::Place(ItemPlace::Equipment{entity,slot})=>{
   let living=host.entity(*entity).and_then(|e|host.living(e)).ok_or(())?;
   if !same(&living.equipment(host,*slot),old){return Err(())}
   // The generic equipment item handler rejects player-only armor on a
   // wandering-trader template. setItemSlot writes the living slot directly.
   if living.set_equipment(host,*slot,new.clone())!=Ok(true){return Err(())}
 }
 Slot::Place(ItemPlace::PlayerSlot{player,slot})=>{
   // The authoritative player inventory setter is journaled by the NCLR
   // host, including guest players. Do not clear/reinsert via an inventory
   // capability which can redirect an insertion to a different slot.
   let p=host.player(*player).ok_or(())?;
   if !(0..36).contains(slot)||!same(&player_slot(host,*player,*slot),old){return Err(())}
   p.set_inventory_slot(host,*slot as u32,new.clone()).map_err(|_|())?;
   if !same(&player_slot(host,*player,*slot),new){return Err(())}
 }
 Slot::Place(p)=>{
   let strict=ItemPlace::Strict(Box::new(p.clone()));
   if !same(&p.stack(host),old){return Err(())}
   if let Some(s)=old{if strict.extract(host,tx,&ItemResource::of(s),s.count())!=s.count(){return Err(())}}
   if let Some(s)=new{if strict.insert(host,tx,&ItemResource::of(s),s.count())!=s.count(){return Err(())}}
   if !same(&p.stack(host),new){return Err(())}
 }
 }Ok(())
}
fn player_slot(h:&dyn ServerHost,uuid:u128,slot:i32)->Option<ItemStack>{
 if !(0..36).contains(&slot){return None}
 h.player(uuid)?.inventory_slots(h)?.into_iter().find(|(i,_)|*i==slot as u32).map(|(_,s)|s)
}
// Capture actual native player inventory, not the menu's mirrored slots.
fn refund_player_snapshot(h:&dyn ServerHost,uuid:u128)->Option<Vec<Option<ItemStack>>>{
 let mut v=vec![None;36];
 for (n,stack) in h.player(uuid)?.inventory_slots(h)?{
  if n>=36{continue}
  if v[n as usize].is_some(){return None}
  v[n as usize]=Some(stack);
 }
 Some(v)
}
fn same_inventory(a:&[Option<ItemStack>],b:&[Option<ItemStack>])->bool{
 a.len()==b.len()&&a.iter().zip(b).all(|(a,b)|same(a,b))
}
// Pure component-aware merge plan: return as much as fits, retain every
// remainder in its original crafting grid cell. No output preview is used.
fn plan_craft_refund(h:&dyn Host,data:&StackList<ItemResource>,player:&[Option<ItemStack>])->Option<(StackList<ItemResource>,Vec<Option<ItemStack>>,u32)>{
 if player.len()!=36{return None}
 let mut next=data.clone();let mut slots=player.to_vec();let mut moved=0u32;
 for i in super::maid_craft::GRID..super::maid_craft::OUT{
  let Some(stack)=peek(data,i)else{continue};
  let resource=ItemResource::of(&stack);let max=stack_limit(h,&stack);
  let counts:Vec<_>=slots.iter().map(|prev|(match prev{
   None=>Some(0),Some(p) if resource.matches(p)=>Some(p.count()),_=>None
  },max)).collect();
  let plan=quick_plan(stack.count(),&counts);
  let mut left=stack.count();
  for (j,n) in plan{
   let total=slots[j].as_ref().map_or(0,ItemStack::count).checked_add(n)?;
   slots[j]=Some(with_count(&stack,total)?);left=left.checked_sub(n)?;moved=moved.checked_add(n)?;
  }
  if left!=stack.count(){
   next[i]=with_count(&stack,left).map(|s|(ItemResource::of(&s),left));
  }
 }
 Some((next,slots,moved))
}
// Exact additive insertions (same strict native path as quick_move) and
// authoritative RAW_BAG write share one journal. On any stale/unknown slot
// or refused insertion roll back every change. Never drop unreturned items.
pub(crate) fn refund_craft_grid(h:&mut dyn ServerHost,uuid:u128,id:u32)->Option<bool>{
 let before=storage(h,id).ok()?;
 if device_from_bag(h,&before)!=1{return None}
 let has_grid=|data:&StackList<ItemResource>|(super::maid_craft::GRID..super::maid_craft::OUT).any(|i|peek(data,i).is_some());
 if !has_grid(&before){return Some(true)}
 let previous=refund_player_snapshot(h,uuid)?;
 let (next,slots,moved)=plan_craft_refund(h,&before,&previous)?;
 let all=!has_grid(&next);
 if moved==0{return Some(false)}
 h.transaction(|h,tx|{
  if !storage_unchanged(&storage(h,id).map_err(|_|())?,&before){return Err(())}
  if !same_inventory(&refund_player_snapshot(h,uuid).ok_or(())?,&previous){return Err(())}
  for (i,(old,new)) in previous.iter().zip(&slots).enumerate(){
   if same(old,new){continue}
   let stack=new.as_ref().ok_or(())?;
   let resource=ItemResource::of(stack);
   if old.as_ref().is_some_and(|old|!resource.matches(old)){return Err(())}
   let add=stack.count().checked_sub(old.as_ref().map_or(0,ItemStack::count)).ok_or(())?;
   if add==0{return Err(())}
   let place=ItemPlace::Strict(Box::new(ItemPlace::PlayerSlot{player:uuid,slot:i as i32}));
   if place.insert(h,tx,&resource,add)!=add{return Err(())}
   if !same(&player_slot(h,uuid,i as i32),new){return Err(())}
  }
  BAG.set_device_contents(h,Holder::Entity(id),&next).map_err(|_|())?;
  Ok::<(),()>(())
 }).ok()?;
 Some(all)
}
fn with_count(s:&ItemStack,n:u32)->Option<ItemStack>{if n==0{return None}let mut s=s.clone();s.set_count(n).ok()?;Some(s)}
fn armor_slot(host:&dyn Host,stack:&ItemStack)->Option<EquipmentSlot>{
 let id=stack.item().id(host);
 let slot=ItemResource::of(stack).equippable_slot(host).or_else(||{
  let name=id.strip_prefix("minecraft:")?;
  if name.ends_with("_helmet")||matches!(name,"turtle_helmet"|"carved_pumpkin"){Some("head".into())}
  else if name.ends_with("_chestplate")||name=="elytra"{Some("chest".into())}
  else if name.ends_with("_leggings"){Some("legs".into())}
  else if name.ends_with("_boots"){Some("feet".into())}else{None}
 })?;
 match slot.rsplit(':').next()? {
  "head"=>Some(EquipmentSlot::Head),"chest"=>Some(EquipmentSlot::Chest),
  "legs"=>Some(EquipmentSlot::Legs),"feet"=>Some(EquipmentSlot::Feet),_=>None
 }
}
fn weapon_slot(host:&dyn Host,stack:&ItemStack)->Option<EquipmentSlot>{
 let id=stack.item().id(host);
 let name=id.rsplit(':').next()?;
 if name=="shield" || name=="totem_of_undying" {return Some(EquipmentSlot::OffHand)}
 if name.ends_with("_sword")||name.ends_with("_axe")||matches!(name,"bow"|"crossbow"|"trident"|"mace"|"fishing_rod"|"extinguisher"|"hakurei_gohei"|"sanae_gohei") {return Some(EquipmentSlot::MainHand)}
 None
}
fn max_for(host:&dyn Host,s:&Slot,stack:&ItemStack)->u32{
 let resource=ItemResource::of(stack);
 let max=match resource.value(host,&ComponentId::new("minecraft:max_stack_size").unwrap()){Some(Tag::Int(x))=>x.max(1) as u32,_=>host.max_stack_size(stack.item()).unwrap_or(64)};
 match s{
 Slot::Bag(i) if (*i<36||(EXTRA_BAG_START..EXTRA_BAG_START+9).contains(i))&&!super::maid_bag_rules::allows(host,stack)=>0,
 Slot::Bag(i) if *i==super::maid_oven::OUT=>0,
 Slot::Bag(i) if *i==super::maid_oven::FUEL=>max.min(super::maid_oven::fuel_capacity(host,stack)),
 Slot::Bag(i) if *i==PACK_INDEX=>if capacity(host,stack)>0{1}else{0},
 Slot::Bag(i) if (BAUBLE_INDEX..BAUBLE_INDEX+BAUBLE_COUNT).contains(i)=>if bauble(host,stack){1}else{0},
 Slot::Place(ItemPlace::Equipment{slot,..})=>match slot{
 EquipmentSlot::MainHand|EquipmentSlot::OffHand=>1,
 _=>{let want=match slot{EquipmentSlot::Head=>"head",EquipmentSlot::Chest=>"chest",EquipmentSlot::Legs=>"legs",EquipmentSlot::Feet=>"feet",_=>""};
 if armor_slot(host,stack)==Some(*slot){1}else{let _=want;0}}
 },
 _=>max.min(64)
 }
}
fn accepts(host:&dyn Host,slot:&Slot,stack:&ItemStack)->bool{
 let max=match slot {Slot::Place(ItemPlace::Equipment{slot:EquipmentSlot::MainHand|EquipmentSlot::OffHand,..})=>1,_=>max_for(host,slot,stack)};
 stack.count()<=max
}
fn may_remove(data:&StackList<ItemResource>,index:usize)->bool{
 index!=BACKPACK || (!(BASE_BAG..MAX_BAG).map(bag_index).any(|i|data.get(i).is_some_and(Option::is_some)) && !data.iter().enumerate().any(|(i,v)|i>=200&&v.is_some()))
}
/// Click-to-select and click-to-place. All actual item movement happens on the server.
/// The menu cursor is deliberately not used, since its client and server copies may differ.
pub fn select_or_move(host:&mut dyn ServerHost,uuid:u128,e:EntityRef,page:usize,bag_page:usize,selected:Option<usize>,index:usize,view:usize,right:bool)->Option<usize>{
 let id=e.id();
 if view==3&&index<2 {
  return if !right&&selected.is_some_and(|i|tank_bucket_transfer(host,uuid,e,i,index==0)){None}else{selected};
 }
 let Ok(mut data)=storage(host,id)else{return selected};
 let pack=peek(&data,PACK_INDEX);
 let cap=pack.as_ref().map_or(9,|s|capacity(host,s));
 let ender=pack.as_ref().is_some_and(|s|is_ender_pack(host,s));
 let limit=bauble_limit(favor(host,id));
 let actual=device_from_bag(host,&data);
 let resolve=|i|slot(uuid,id,i,cap,ender,page,bag_page,limit,view,actual);
 let Some(dst)=resolve(index)else{return selected};
 let b=read(host,&data,&dst);
 let Some(from)=selected else{return if b.is_some(){Some(index)}else{None}};
 if from==index{return None}
 let Some(src)=resolve(from)else{return None};
 let a=read(host,&data,&src);
 let Some(ref stack)=a else{return None};
 // A direct menu swap cannot run furnace/tank takeoff or load a stored
 // tank payload. Use the authoritative right-click/shears exchange instead.
 if (from==BACKPACK||index==BACKPACK)&&[a.as_ref(),b.as_ref()].into_iter().flatten().any(|s|matches!(device_kind_id(&s.item().id(host)),2|3)){
  if let Some(p)=host.player(uuid){let _=p.action_bar(host,Text::literal("手持背包或剪刀右键女仆以更换设备背包"));}
  return Some(from)
 }
 if !may_remove(&data,from)||!may_remove(&data,index){return Some(from)}
 // Same-item deposits stack up to the destination limit; a right click
 // transfers one item. A different item swaps only when BOTH slots accept it.
 let (new_a,new_b)=if b.as_ref().is_none_or(|v|ItemResource::of(stack).matches(v)){
  let existing=b.as_ref().map_or(0,ItemStack::count);
  let cap=max_for(host,&dst,stack);
  let Some(n)=deposit_count(stack.count(),existing,cap,right)else{return Some(from)};
  let Some(dest)=with_count(stack,existing+n)else{return Some(from)};
  let rest=with_count(stack,stack.count()-n);
  if !accepts(host,&dst,&dest){return Some(from)}
  (rest,Some(dest))
 }else{
  if right||!accepts(host,&dst,stack)||b.as_ref().is_some_and(|v|!accepts(host,&src,v)){return Some(from)}
  (b.clone(),a.clone())
 };
 // One exact replacement per slot. Host player writes and attachment writes
 // are journaled together, so an error rolls the transfer back.
 let result=host.transaction(|h,tx|{
  write(h,tx,&mut data,&src,&a,&new_a)?;
  write(h,tx,&mut data,&dst,&b,&new_b)?;
  if matches!(src,Slot::Bag(i) if i==super::maid_oven::INPUT){
   super::maid_oven::input_changed(h,id,a.as_ref(),new_a.as_ref()).map_err(|_|())?;
  }
  if matches!(dst,Slot::Bag(i) if i==super::maid_oven::INPUT){
   super::maid_oven::input_changed(h,id,b.as_ref(),new_b.as_ref()).map_err(|_|())?;
  }
  if matches!(src,Slot::Bag(_))||matches!(dst,Slot::Bag(_)){
   if matches!(view,1..=3){BAG.set_device_contents(h,Holder::Entity(id),&data).map_err(|_|())?;}
   else{BAG.set(h,Holder::Entity(id),data).map_err(|_|())?;}
  }
  Ok::<(),()>(())
 });
 if result.is_err() {
  if let Slot::Place(ItemPlace::Equipment{entity,slot})=&src {
   if let Some(l)=host.entity(*entity).and_then(|e|host.living(e)){let _=l.set_equipment(host,*slot,a.clone());}
  }
  if let Slot::Place(ItemPlace::Equipment{entity,slot})=&dst {
   if let Some(l)=host.entity(*entity).and_then(|e|host.living(e)){let _=l.set_equipment(host,*slot,b.clone());}
  }
  super::log::slog(host,&format!("maid transfer refused: source {from} destination {index}"));
  if let Some(p)=host.player(uuid){let _=p.action_bar(host,ui("transfer_failed"));}
  Some(from)
 }else if new_a.is_some()&&new_b.as_ref().is_some_and(|v|ItemResource::of(stack).matches(v))&&!b.as_ref().is_some_and(|v|!ItemResource::of(stack).matches(v)){Some(from)}else{None}
}

// Touch adapter for the source tank's two one-item bucket slots. The player
// selects a real inventory bucket and taps the transfer control; output is
// returned to the same slot or a free native player slot, never synthesized
// in the fake container. Only water is currently supported by this port.
fn tank_bucket_transfer(host:&mut dyn ServerHost,uuid:u128,e:EntityRef,selected:usize,fill:bool)->bool{
 use super::maid_tank::{self,WATER};
 let id=e.id();
 let Some(slot)=tank_player_slot(selected)else{return false};
 if !maid_tank::has_tank(host,id){return false}
 let Some(source)=tank_read(host,uuid,slot)else{return false};
 let (from,to)=if fill{("minecraft:water_bucket","minecraft:bucket")}else{("minecraft:bucket","minecraft:water_bucket")};
 let Some(from_key)=Identifier::parse_namespaced(from).and_then(|i|host.item_key(&i))else{return false};
 let Some(to_key)=Identifier::parse_namespaced(to).and_then(|i|host.item_key(&i))else{return false};
 // Reject stacks with custom components instead of silently destroying them.
 if source.count()==0||!ItemResource::of(&ItemStack::of(from_key)).matches(&source){return false}
 let holder=Holder::Entity(id);
 let Ok(saved)=WATER.get_existing(host,holder)else{return false};
 let Some(next)=maid_tank::bucket_plan(saved.unwrap_or(0),fill)else{return false};
 let dest=if source.count()==1{slot}else{
  let Some(free)=(0..36).find(|i|*i!=slot&&tank_read(host,uuid,*i).is_none())else{return false};free
 };
 let src=ItemPlace::Strict(Box::new(ItemPlace::PlayerSlot{player:uuid,slot}));
 let dst=ItemPlace::Strict(Box::new(ItemPlace::PlayerSlot{player:uuid,slot:dest}));
 let rest=with_count(&source,source.count()-1);
 let output=ItemStack::of(to_key);
 let result=host.transaction(|h,tx|{
  if !maid_tank::has_tank(h,id)||WATER.get_existing(h,holder).map_err(|_|())?!=saved{return Err(())}
  if !same(&tank_read(h,uuid,slot),&Some(source.clone()))||
      (dest!=slot&&tank_read(h,uuid,dest).is_some()){return Err(())}
  if src.extract(h,tx,&ItemResource::of(&source),1)!=1||!same(&tank_read(h,uuid,slot),&rest){return Err(())}
  if dst.insert(h,tx,&ItemResource::of(&output),1)!=1||!same(&tank_read(h,uuid,dest),&Some(output.clone())){return Err(())}
  if dest!=slot&&!same(&tank_read(h,uuid,slot),&rest){return Err(())}
  WATER.set(h,holder,next).map_err(|_|())?;
  if WATER.get_existing(h,holder).map_err(|_|())?!=Some(next){return Err(())}
  Ok::<(),()>(())
 });
 if result.is_err(){if let Some(p)=host.player(uuid){let _=p.action_bar(host,ui("transfer_failed"));}}
 result.is_ok()
}
fn tank_read(h:&mut dyn ServerHost,uuid:u128,slot:i32)->Option<ItemStack>{
 if !(0..36).contains(&slot){return None}
 ItemPlace::PlayerSlot{player:uuid,slot}.stack(h)
}
fn tank_player_slot(i:usize)->Option<i32>{
 match i{54..=80=>Some((i-54+9) as i32),81..=89=>Some((i-81) as i32),_=>None}
}
#[test]fn tank_click_targets_only_native_player_inventory(){
 assert_eq!(tank_player_slot(54),Some(9));assert_eq!(tank_player_slot(80),Some(35));
 assert_eq!(tank_player_slot(81),Some(0));assert_eq!(tank_player_slot(89),Some(8));
 assert!((0..54).all(|i|tank_player_slot(i).is_none()));assert_eq!(tank_player_slot(90),None);
 let mut slots=(54..90).map(|i|tank_player_slot(i).unwrap()).collect::<Vec<_>>();
 slots.sort();assert_eq!(slots,(0..36).collect::<Vec<_>>());
}

#[test]fn tank_actual_native_bucket_transaction(){
 use mod_api::prelude::{ItemsHost,EntitiesHost};
 let mut h=mod_api::testing::FakeHost::new();
 let names=["minecraft:water_bucket","minecraft:bucket","touhou_little_maid:tank_backpack","minecraft:stone"];
 let ids=names.map(|s|Identifier::parse_namespaced(s).unwrap());
 h.registries.resolve_items(ids.clone()).unwrap();
 let [water,empty,pack,stone]=ids.map(|i|ItemStack::of(h.item_key(&i).unwrap()));
 h.join(1,10).slots.insert(0,water.clone());
 h.level.entity(20,"minecraft:wandering_trader");
 let e=h.entity(20).unwrap();
 let mut bag=vec![None;PACK_INDEX+1];bag[PACK_INDEX]=Some((ItemResource::of(&pack),1));
 let holder=Holder::Entity(20);let saved=encode_bag(&h,&bag).unwrap();RAW_BAG.set(&mut h.attachments,holder,saved).unwrap();
 assert!(tank_bucket_transfer(&mut h,1,e,81,true));
 assert_eq!(super::maid_tank::water(&mut h,20),1000);
 assert_eq!(h.players.get(1).unwrap().slots.get(&0),Some(&empty));
 assert!(tank_bucket_transfer(&mut h,1,e,81,false));
 assert_eq!(super::maid_tank::water(&mut h,20),0);
 assert_eq!(h.players.get(1).unwrap().slots.get(&0),Some(&water));
 // Full tank and unsupported items cannot consume inventory.
 super::maid_tank::WATER.set(&mut h.attachments,holder,10000).unwrap();
 assert!(!tank_bucket_transfer(&mut h,1,e,81,true));
 assert_eq!(h.players.get(1).unwrap().slots.get(&0),Some(&water));
 let mut two=empty.clone();two.set_count(2).unwrap();
 h.join(1,10).slots.insert(0,two.clone());
 for i in 1..36{h.join(1,10).slots.insert(i,stone.clone());}
 assert!(!tank_bucket_transfer(&mut h,1,e,81,false));
 assert_eq!(h.players.get(1).unwrap().slots.get(&0),Some(&two));
 assert_eq!(super::maid_tank::water(&mut h,20),10000);
 h.join(1,10).slots.remove(&5);
 assert!(tank_bucket_transfer(&mut h,1,e,81,false));
 assert_eq!(h.players.get(1).unwrap().slots.get(&0),Some(&empty));
 assert_eq!(h.players.get(1).unwrap().slots.get(&5),Some(&water));
 assert_eq!(super::maid_tank::water(&mut h,20),9000);
 assert!(h.players.get(1).unwrap().given.is_empty());
}
fn deposit_count(source:u32,dest:u32,capacity:u32,right:bool)->Option<u32>{
 let n=source.min(capacity.saturating_sub(dest)).min(if right{1}else{u32::MAX});(n>0).then_some(n)
}
#[test]fn bag_deposit_conserves_items(){
 for (src,dst,cap,right,expect) in [(64,0,64,false,Some(64)),(20,60,64,false,Some(4)),(20,60,64,true,Some(1)),(2,64,64,false,None),(64,0,1,false,Some(1)),(0,0,64,false,None)]{
  assert_eq!(deposit_count(src,dst,cap,right),expect);
  if let Some(n)=expect{assert_eq!(src-n+dst+n,src+dst);assert!(dst+n<=cap);}
 }
}
/// Original quickMoveStack-style inventory transfer: merge matching stacks
/// first, then accessible empty storage. A single click performs a bounded
/// server-side transaction instead of requiring a two-click selection.
fn quick_plan(source:u32,slots:&[(Option<u32>,u32)])->Vec<(usize,u32)>{
 let mut left=source;let mut plan=Vec::new();
 for empty in [false,true]{for (i,(count,limit)) in slots.iter().enumerate(){
  let Some(count)=count else{continue};if (*count==0)!=empty{continue}
  let n=left.min(limit.saturating_sub(*count));if n>0{plan.push((i,n));left-=n}
  if left==0{return plan}
 }}plan
}
pub fn quick_move(host:&mut dyn ServerHost,uuid:u128,_menu:MenuRef,e:EntityRef,page:usize,bag_page:usize,index:usize)->bool{
 let id=e.id();let Ok(mut data)=storage(host,id)else{return false};let before=data.clone();
 let pack=peek(&data,PACK_INDEX);let cap=pack.as_ref().map_or(BASE_BAG,|s|capacity(host,s));
 let ender=pack.as_ref().is_some_and(|s|is_ender_pack(host,s));let limit=bauble_limit(favor(host,id));
 // Restrict this shortcut to the visible storage and actual player slots.
 // Armor, hands, accessory and backpack equipment remain explicit actions.
 let from_player=(54..90).contains(&index);
 if !from_player&&!(6..42).contains(&index){return false}
 let Some(src)=slot(uuid,id,index,cap,ender,page,bag_page,limit,0,0)else{return false};
 // The ender-chest setter cannot distinguish an unrepresentable item from
 // an empty guest slot. Keep that special inventory on the explicit path;
 // quick storage uses only the maid's actual local backpack cells.
 if matches!(src,Slot::Ender(..)){return false}
 let Some(stack)=read(host,&data,&src)else{return false};
 let destinations:Vec<Slot>=if from_player{
  bag_indices(local_capacity(host,&data)).map(Slot::Bag).collect()
 }else{
  // Original container transfers back into the player in reverse menu order.
  (54..90).rev().filter_map(|i|slot(uuid,id,i,cap,ender,page,bag_page,limit,0,0)).collect()
 };
 let previous:Vec<_>=destinations.iter().map(|s|read(host,&data,s)).collect();
 let resource=ItemResource::of(&stack);
 let slots:Vec<_>=destinations.iter().zip(&previous).map(|(s,old)|{
  let n=match old{None=>Some(0),Some(v) if resource.matches(v)=>Some(v.count()),_=>None};(n,max_for(host,s,&stack))
 }).collect();
 let plan=quick_plan(stack.count(),&slots);let moved=plan.iter().map(|(_,n)|*n).sum::<u32>();
 if moved==0{if let Some(p)=host.player(uuid){let _=p.action_bar(host,ui("quick_full"));}return false}
 let remaining=with_count(&stack,stack.count()-moved);
 let touches_local=matches!(src,Slot::Bag(_))||plan.iter().any(|(i,_)|matches!(destinations[*i],Slot::Bag(_)));
 let result=host.transaction(|h,tx|{
  if !storage_unchanged(&storage(h,id).map_err(|_|())?,&before){return Err(())}
  if let Slot::Place(place)=&src{
   if !same(&read(h,&data,&src),&Some(stack.clone())){return Err(())}
   if ItemPlace::Strict(Box::new(place.clone())).extract(h,tx,&resource,moved)!=moved||!same(&read(h,&data,&src),&remaining){return Err(())}
  }else{write(h,tx,&mut data,&src,&Some(stack.clone()),&remaining)?;}
  for (i,n) in plan{
   let old=&previous[i];let count=old.as_ref().map_or(0,ItemStack::count)+n;
   let dest=with_count(&stack,count).ok_or(())?;
   if !accepts(h,&destinations[i],&dest){return Err(())}
   if let Slot::Place(place)=&destinations[i]{
    // A direct replacement could erase an unrepresentable native item.
    // Strict additive insertion refuses occupied incompatible native slots;
    // validate the exact destination afterwards to reject redirection.
    if !same(&read(h,&data,&destinations[i]),old){return Err(())}
    if ItemPlace::Strict(Box::new(place.clone())).insert(h,tx,&resource,n)!=n||!same(&read(h,&data,&destinations[i]),&Some(dest)){return Err(())}
   }else{write(h,tx,&mut data,&destinations[i],old,&Some(dest))?;}
  }
  if touches_local{BAG.set(h,Holder::Entity(id),data).map_err(|_|())?;}
  Ok::<(),()>(())
 });
 if result.is_err(){super::log::slog(host,&format!("maid quick transfer refused: source {index}"));if let Some(p)=host.player(uuid){let _=p.action_bar(host,ui("transfer_failed"));}return false}
 true
}
#[test]fn quick_move_merges_then_fills_and_conserves(){
 let slots=[(Some(0),64),(Some(61),64),(None,64),(Some(63),64),(Some(0),16)];
 assert_eq!(quick_plan(70,&slots),vec![(1,3),(3,1),(0,64),(4,2)]);
 let p=quick_plan(100,&[(Some(63),64),(None,64),(Some(0),16),(Some(64),64)]);assert_eq!(p,vec![(0,1),(2,16)]);
 assert_eq!(quick_plan(1,&[(Some(64),64),(None,64)]),vec![]);assert_eq!(quick_plan(0,&slots),vec![]);
 assert_eq!(quick_plan(3,&[(Some(0),1),(Some(0),1)]),vec![(0,1),(1,1)]);
}
/// Independent touch-friendly fallback: sneak-right-click a maid with an
/// ordinary item to store it. All accepted counts are committed atomically.
pub fn deposit_held(h:&mut dyn ServerHost,e:EntityRef,p:PlayerRef,hand:Hand)->bool{
 let place=ItemPlace::PlayerHand{player:p.uuid(),hand};
 let Some(stack)=place.stack(h)else{return false};
 if !super::maid_bag_rules::allows(h,&stack){let _=p.action_bar(h,ui("transfer_failed"));return true}
 let Ok(mut data)=storage(h,e.id())else{return false};
 let cap=local_capacity(h,&data);let r=ItemResource::of(&stack);
 let max=match r.value(h,&ComponentId::new("minecraft:max_stack_size").unwrap()){Some(Tag::Int(i))=>i.clamp(1,64)as u32,_=>h.max_stack_size(stack.item()).unwrap_or(64).min(64)};
 let mut left=stack.count();
 for i in bag_indices(cap){if let Some((resource,n))=data.get_mut(i).and_then(Option::as_mut){if resource.matches(&stack){let take=left.min(max.saturating_sub(*n));*n+=take;left-=take;}}}
 for i in bag_indices(cap){if left==0{break}if data.get(i).is_none_or(Option::is_none){let take=left.min(max);if data.len()<=i{data.resize(i+1,None)}data[i]=Some((r.clone(),take));left-=take;}}
 let moved=stack.count()-left;
 if moved==0{let _=p.action_bar(h,Text::literal("女仆背包已满"));return true}
 let result=h.transaction(|host,tx|{
  if ItemPlace::Strict(Box::new(place.clone())).extract(host,tx,&r,moved)!=moved{return Err(())}
  BAG.set(host,Holder::Entity(e.id()),data).map_err(|_|())
 });
 let _=p.action_bar(h,Text::literal(if result.is_ok(){format!("已存入女仆背包 {moved} 个物品")}else{"存入失败，物品未扣除".into()}));
 if result.is_err(){super::log::slog(h,"maid held deposit transaction refused");}true
}
// Original HandleBackpackEvent exchange, with each device's takeoff
// state handled in the same server transaction as inventory changes.
#[derive(Default)]
struct PackDelay{maid:std::collections::HashMap<u128,u8>,player:std::collections::HashMap<(u128,bool),u8>}
impl PackDelay{
 fn blocked(&self,maid:u128,player:u128,shears:bool)->bool{
  self.maid.contains_key(&maid)||self.player.contains_key(&(player,shears))
 }
 fn start(&mut self,maid:u128,player:u128,shears:bool){self.maid.insert(maid,20);self.player.insert((player,shears),20);}
 fn tick(&mut self){self.maid.retain(|_,n|{*n=n.saturating_sub(1);*n>0});self.player.retain(|_,n|{*n=n.saturating_sub(1);*n>0});}
}
static PACK_DELAY:std::sync::LazyLock<std::sync::Mutex<PackDelay>>=std::sync::LazyLock::new(||std::sync::Mutex::new(PackDelay::default()));
pub fn tick_pack_delay(){PACK_DELAY.lock().unwrap_or_else(|e|e.into_inner()).tick();}
pub fn reset_pack_delay(){*PACK_DELAY.lock().unwrap_or_else(|e|e.into_inner())=PackDelay::default();}
// The source drops excess cells on a capacity decrease. In this port the
// old pack + every excess cell must fit in the authoritative player inventory;
// if not, refuse the entire exchange, leaving both inventories untouched.
fn plan_pack_exchange(h:&dyn Host,data:&StackList<ItemResource>,incoming:Option<&ItemStack>,player:&[Option<ItemStack>],water:i32)->Option<(StackList<ItemResource>,Vec<Option<ItemStack>>,i32)>{
 use super::{maid_craft,maid_oven,maid_tank};
 if player.len()!=36||!(0..=maid_tank::CAP).contains(&water){return None}
 let old=peek(data,PACK_INDEX);
 if old.as_ref().is_some_and(|s|s.count()!=1||capacity(h,s)==0)||incoming.is_some_and(|s|capacity(h,s)==0||old.as_ref().is_some_and(|o|o.item()==s.item()))||old.is_none()&&incoming.is_none(){return None}
 let kind=old.as_ref().map_or(0,|s|device_kind_id(&s.item().id(h)));
 let incoming_kind=incoming.map_or(0,|s|device_kind_id(&s.item().id(h)));
 let mut next=data.clone();let mut slots=player.to_vec();let mut returns=Vec::new();
 let mut next_water=water;
 if let Some(old)=old{
  if kind==3{
   let saved=maid_tank::combined_water(maid_tank::payload(h,&old)?,water)?;
   returns.push(maid_tank::with_payload(h,&old,Some(saved))?);next_water=0;
  }else{returns.push(old);}
 }
 let incoming=if incoming_kind==3{
  let s=incoming?;
  next_water=maid_tank::combined_water(maid_tank::payload(h,s)?,next_water)?;
  Some(maid_tank::with_payload(h,s,None)?)
 }else{incoming.cloned()};
 // A source crafting grid is refunded on close; legacy rows can still
 // contain real ingredients. Furnace INPUT/FUEL/OUT are owned stacks.
 // Any unknown or incompatible device slot is refused, never discarded.
 for (i,_) in data.iter().enumerate().filter(|(i,v)|*i>=200&&v.is_some()){
  let known=matches!(kind,1|2)&&(maid_craft::GRID..maid_craft::OUT).contains(&i)
   ||kind==2&&matches!(i,maid_oven::INPUT|maid_oven::FUEL|maid_oven::OUT);
  if !known{return None}
  returns.push(peek(data,i)?);next[i]=None;
 }
 let cap=incoming.as_ref().map_or(BASE_BAG,|s|storage_capacity(h,s));
 for i in (cap..MAX_BAG).map(bag_index){
  if data.get(i).is_some_and(Option::is_some){returns.push(peek(data,i)?);next[i]=None;}
 }
 for stack in returns{
  let resource=ItemResource::of(&stack);let limit=stack_limit(h,&stack);
  let counts:Vec<_>=slots.iter().map(|p|(match p{None=>Some(0),Some(p) if resource.matches(p)=>Some(p.count()),_=>None},limit)).collect();
  let plan=quick_plan(stack.count(),&counts);
  if plan.iter().map(|(_,n)|*n).sum::<u32>()!=stack.count(){return None}
  for (i,n) in plan{
   slots[i]=Some(with_count(&stack,slots[i].as_ref().map_or(0,ItemStack::count).checked_add(n)?)?);
  }
 }
 if next.len()<=PACK_INDEX{next.resize(PACK_INDEX+1,None)}
 next[PACK_INDEX]=incoming.as_ref().map(|s|(ItemResource::of(s),1));
 Some((next,slots,next_water))
}
pub fn equip_pack(host:&mut dyn ServerHost,e:EntityRef,player:PlayerRef,hand:Hand)->bool{
 let place=ItemPlace::PlayerHand{player:player.uuid(),hand};
 let Some(stack)=place.stack(host)else{return false};
 let shears=stack.item().id(host)=="minecraft:shears";
 if !shears&&capacity(host,&stack)==0{return false}
 let Ok(data)=storage(host,e.id())else{return false};
 let old=peek(&data,PACK_INDEX);
 if shears&&old.is_none(){return false}
 if let Some(old)=old.as_ref(){
  if capacity(host,old)==0{let _=player.action_bar(host,ui("pack_occupied"));return true}
  if !shears&&old.item()==stack.item(){return true}
 }
 let Some(uuid)=e.uuid(host).filter(|u|*u!=0)else{return true};
 let Some(level)=e.level(host).filter(|l|Some(*l)==player.level(host))else{return true};
 let who=player.uuid();
 if PACK_DELAY.lock().unwrap_or_else(|e|e.into_inner()).blocked(uuid,who,shears){return true}
 let Some(creative)=player.has_infinite_materials(host)else{return true};
 let resource=ItemResource::of(&stack);
 let result=host.transaction(|h,tx|{
  if h.entity(e.id())!=Some(e)||e.uuid(h)!=Some(uuid)||e.level(h)!=Some(level)||h.player(who).and_then(|p|p.level(h))!=Some(level)||super::owner_id(h,e.id())!=Some(who){return Err(())}
  if !storage_unchanged(&storage(h,e.id()).map_err(|_|())?,&data)||!same(&place.stack(h),&Some(stack.clone())){return Err(())}
  let next_hand=if creative{Some(stack.clone())}else if shears{
   if stack.count()!=1{return Err(())}
   stack.hurt_and_break(h,level,1,None).map_err(|_|())?
  }else{with_count(&stack,stack.count()-1)};
  if !same(&Some(stack.clone()),&next_hand){
   if shears{write(h,tx,&mut Vec::new(),&Slot::Place(place.clone()),&Some(stack.clone()),&next_hand)?;}
   else if ItemPlace::Strict(Box::new(place.clone())).extract(h,tx,&resource,1)!=1||!same(&place.stack(h),&next_hand){return Err(())}
  }
  let incoming=(!shears).then_some(&stack);
  let old_kind=old.as_ref().map_or(0,|s|device_kind_id(&s.item().id(h)));
  let incoming_kind=incoming.map_or(0,|s|device_kind_id(&s.item().id(h)));
  let holder=Holder::Entity(e.id());
  // Read raw water without clamping a failed or corrupt attachment. Only
  // tank exchange modifies it; a legacy orphan amount is preserved otherwise.
  let tank_change=old_kind==3||incoming_kind==3;
  let saved=if tank_change{super::maid_tank::WATER.get_existing(h,holder).map_err(|_|())?}else{None};
  let needs_returns=old.is_some()||data.iter().enumerate().any(|(i,v)|i>=200&&v.is_some())||(BASE_BAG..MAX_BAG).map(bag_index).any(|i|data.get(i).is_some_and(Option::is_some));
  let previous=if needs_returns{refund_player_snapshot(h,who).ok_or(())?}else{vec![None;36]};
  let (next,slots,next_water)=plan_pack_exchange(h,&data,incoming,&previous,saved.unwrap_or(0)).ok_or(())?;
  {
   for (i,(old,new)) in previous.iter().zip(&slots).enumerate(){
    if same(old,new){continue}
    if !needs_returns{return Err(())}
    let s=new.as_ref().ok_or(())?;let resource=ItemResource::of(s);
    if old.as_ref().is_some_and(|o|!resource.matches(o)){return Err(())}
    let add=s.count().checked_sub(old.as_ref().map_or(0,ItemStack::count)).ok_or(())?;
    if add==0||!same(&player_slot(h,who,i as i32),old){return Err(())}
    let dest=ItemPlace::Strict(Box::new(ItemPlace::PlayerSlot{player:who,slot:i as i32}));
    if dest.insert(h,tx,&resource,add)!=add||!same(&player_slot(h,who,i as i32),new){return Err(())}
   }
  }
  if tank_change{
   if super::maid_tank::WATER.get_existing(h,holder).map_err(|_|())?!=saved{return Err(())}
   super::maid_tank::WATER.set(h,holder,next_water).map_err(|_|())?;
   if super::maid_tank::WATER.get_existing(h,holder).map_err(|_|())?!=Some(next_water){return Err(())}
  }
  if old_kind==2||incoming_kind==2{super::maid_oven::reset_device(h,e.id()).map_err(|_|())?;}
  BAG.set(h,holder,next.clone()).map_err(|_|())?;
  if !storage_unchanged(&storage(h,e.id()).map_err(|_|())?,&next){return Err(())}
  Ok::<(),()>(())
 });
 if result.is_ok(){
  PACK_DELAY.lock().unwrap_or_else(|e|e.into_inner()).start(uuid,who,shears);
  e.play_sound(host,"minecraft:entity.horse.saddle",0.5,1.);
  let _=player.action_bar(host,if shears{Text::translate("overlay.touhou_little_maid.remove_backpack.tips",vec![])}else{ui("pack_equipped")});
 }else{
  let _=player.action_bar(host,ui("transfer_failed"));
  super::log::slog(host,"maid backpack exchange refused; no inventory changes");
 }
 true
}
// The original EntityMaid calls getTakeOffItemStack before onSpawnTombstone.
// A tank stores its fluid in the returned item, not in the grave or revived
// maid. Only the equipped pack slot is eligible; a grave's flattened list
// (or another carried tank) must never be treated as equipped storage.
fn death_tank_item(h:&dyn Host,pack:&ItemStack,saved:i32)->Option<ItemStack>{
 use super::maid_tank as tank;
 if pack.count()!=1||!tank::is_tank(h,pack){return None}
 let amount=tank::combined_water(tank::payload(h,pack)?,saved)?;
 tank::with_payload(h,pack,Some(amount))
}
pub fn drop_storage(host:&mut dyn ServerHost,e:u32,drops:&mut Vec<ItemDrop>,maid_death:bool,vanishing:bool){
 let Some(pos)=host.entity(e).and_then(|r|r.position(host))else{return;};
 drop_storage_at(host,e,pos,drops,maid_death,vanishing);
}
// The source destroys cursed stacks in the combined maid inventories,
// before returning its separately equipped backpack and device contents.
fn combined_death_slot(i:usize)->bool{
 i<PACK_INDEX||(BAUBLE_INDEX..BAUBLE_INDEX+BAUBLE_COUNT).contains(&i)||(EXTRA_BAG_START..EXTRA_BAG_START+9).contains(&i)
}
fn death_storage_stacks(data:&StackList<ItemResource>,equipped_return:Option<&ItemStack>,vanishing:bool,mut cursed:impl FnMut(&ItemStack)->bool)->(Vec<ItemStack>,bool){
 let mut vanished=false;
 let held=data.iter().enumerate().filter_map(|(i,v)|{
  if i==PACK_INDEX{if let Some(pack)=equipped_return{return Some(pack.clone())}}
  let (r,n)=v.as_ref()?;let stack=r.to_stack(*n)?;
  if vanishing&&combined_death_slot(i)&&cursed(&stack){vanished=true;None}else{Some(stack)}
 }).collect();
 (held,vanished)
}
fn drop_storage_at(host:&mut dyn ServerHost,e:u32,pos:[f64;3],drops:&mut Vec<ItemDrop>,maid_death:bool,vanishing:bool){
 let Ok(data)=storage(host,e)else{return};
 let holder=Holder::Entity(e);
 let mut clear_water=false;
 let mut equipped_return=None;
 if maid_death{
  if let Some(pack)=peek(&data,PACK_INDEX).filter(|s|super::maid_tank::is_tank(host,s)){
   equipped_return=super::maid_tank::WATER.get_existing(host,holder).ok().and_then(|n|death_tank_item(host,&pack,n.unwrap_or(0)));
   clear_water=equipped_return.is_some();
   if !clear_water{
    // Unrepresentable or conflicting legacy fluids: return the original
    // stack intact, never invent a merged quantity or erase its payload.
    super::log::slog(host,"maid death: tank payload could not be reconciled; preserving original tank item");
   }
  }
 }
 let (held,vanished)=death_storage_stacks(&data,equipped_return.as_ref(),maid_death&&vanishing,|stack|super::tombstone::has_unprotected_vanishing(host,stack));
 if held.is_empty()&&!vanished{return}
 // Clear real owned stacks BEFORE appending to finalized drops. Repeated
 // death/fallback callbacks see no pack and cannot return the water twice.
 // This also covers the native-drop fallback if grave spawn is refused.
 // The holder is already dying; avoid querying or broadcasting its
 // cosmetic backpack pose. Remove the same authoritative raw bag.
 if RAW_BAG.remove(host,holder).is_ok()&&matches!(RAW_BAG.get_existing(host,holder),Ok(None)){
  if clear_water&&super::maid_tank::WATER.remove(host,holder).is_err(){
   super::log::slog(host,"maid death: water attachment cleanup refused after pack removal");
  }
  for stack in held{drops.push(ItemDrop::new(stack,pos,[0.,0.15,0.],10));}
 }
}

fn bauble(host:&dyn Host,stack:&ItemStack)->bool {
 let id=stack.item().id(host);
 matches!(id.as_str(),"minecraft:totem_of_undying"|"touhou_little_maid:mute_bauble"|"touhou_little_maid:ultramarine_orb_elixir"|"touhou_little_maid:explosion_protect_bauble"|"touhou_little_maid:fire_protect_bauble"|"touhou_little_maid:projectile_protect_bauble"|"touhou_little_maid:magic_protect_bauble"|"touhou_little_maid:fall_protect_bauble"|"touhou_little_maid:drown_protect_bauble"|"touhou_little_maid:nimble_fabric"|"touhou_little_maid:item_magnet_bauble"|"touhou_little_maid:wireless_io")
}
pub fn muted(host:&mut dyn ServerHost,id:u32)->bool {
 let limit=bauble_limit(favor(host,id));
 let Ok(data)=storage(host,id)else{return false};
 let Some(key)=Identifier::parse_namespaced("touhou_little_maid:mute_bauble").and_then(|i|host.item_key(&i))else{return false};
 (BAUBLE_INDEX..BAUBLE_INDEX+limit).any(|i|peek(&data,i).is_some_and(|s|s.item()==key))
}

/// Look up equipped accessories without changing the saved inventory.
pub fn has_bauble(host:&mut dyn ServerHost,id:u32,name:&str)->bool {
 let limit=bauble_limit(favor(host,id));
 let Ok(data)=storage(host,id)else{return false};
 let Some(key)=Identifier::parse_namespaced(name).and_then(|i|host.item_key(&i))else{return false};
 (BAUBLE_INDEX..BAUBLE_INDEX+limit).any(|i|peek(&data,i).is_some_and(|s|s.item()==key))
}

/// Equip or swap a held armor piece or weapon directly on an owned maid.
pub fn equip_held(host:&mut dyn ServerHost,e:EntityRef,player:PlayerRef,hand:Hand)->bool {
 let place=ItemPlace::PlayerHand{player:player.uuid(),hand};
 let Some(stack)=place.stack(host)else{return false};
 let Some(slot)=armor_slot(host,&stack).or_else(||weapon_slot(host,&stack))else{return false};
 let dest=ItemPlace::Equipment{entity:e.id(),slot};
 let old=dest.stack(host);
 if old.is_some() && stack.count()!=1 {return false}
 let creative=player.has_infinite_materials(host)==Some(true);
 if creative && old.is_some(){return false}
 let mut data=Vec::new();
 let result=host.transaction(|h,tx|{
  let one=with_count(&stack,1);
  let rest=with_count(&stack,stack.count()-1);
  if !creative {write(h,tx,&mut data,&Slot::Place(place.clone()),&Some(stack.clone()),&None)?;}
  write(h,tx,&mut data,&Slot::Place(dest.clone()),&old,&None)?;
  if !creative {
   write(h,tx,&mut data,&Slot::Place(place),&None,if old.is_some(){&old}else{&rest})?;
  }
  write(h,tx,&mut data,&Slot::Place(dest),&None,&one)?;
  Ok::<(),()>(())
 });
 result.is_ok()
}

/// Read the effective food component, including an item's defaults and stack overrides.
fn food_value(host:&dyn Host,stack:&ItemStack)->Option<f32>{
 let key=ComponentId::new("minecraft:food")?;
 let Tag::Compound(food)=ItemResource::of(stack).value(host,&key)? else{return None};
 let n=match food.get(&"nutrition".into())?{
  Tag::Int(n)=>*n as f32,Tag::Byte(n)=>*n as f32,Tag::Short(n)=>*n as f32,_=>return None
 };
 if n>0.{Some(n.min(20.))}else{None}
}
fn needs_healing(host:&mut dyn ServerHost,e:EntityRef)->bool{
 host.living(e).is_some_and(|l|match (l.health(host),l.max_health(host)){
  (Some(h),Some(m))=>h>0.&&h<m,_=>false
 })
}
fn eat_effect(host:&mut dyn ServerHost,e:EntityRef,n:f32){
 if let Some(l)=host.living(e){let _=l.heal(host,n);}
 e.play_sound(host,"minecraft:entity.generic.eat",0.8,1.);
}
/// Owner meals can heal or build affinity even at full health, on original meal cooldown.
pub fn feed_held(host:&mut dyn ServerHost,e:EntityRef,player:PlayerRef,hand:Hand)->bool{
 let place=ItemPlace::PlayerHand{player:player.uuid(),hand};
 let Some(stack)=place.stack(host)else{return false};
 let Some(n)=food_value(host,&stack)else{return false};
 if !needs_healing(host,e)&&!meal_ready(host,e){return false}
 let r=ItemResource::of(&stack);
 let creative=player.has_infinite_materials(host)==Some(true);
 if host.transaction(|h,tx|{if creative||place.extract(h,tx,&r,1)==1{Ok(())}else{Err(())}}).is_err(){return false}
 eat_effect(host,e,n);
 if favor_apply(host,e,"meal",1,3600){
  let points=favor(host,e.id());let _=player.action_bar(host,Text::translate("nclr.touhou_little_maid.favor_gain",vec![Text::literal(points.to_string())]));
  e.play_sound(host,"minecraft:entity.experience_orb.pickup",0.55,1.25);
 }
 true
}
/// The old meal key is retained as the persistent work-meal cooldown,
/// including existing saves. Unlike a generic favor award, zero points
/// also consume the original 3-minute cooldown.
fn work_meal_counter_ready(d:&Compound)->bool{
 match d.get(&"meal".into()){None=>true,Some(Tag::Int(n))=>*n<=0,_=>false}
}
pub fn work_meal_ready(h:&mut dyn ServerHost,e:EntityRef)->bool{
 FAVOR_CD.get_existing(h,Holder::Entity(e.id())).is_ok_and(|d|d.is_none_or(|d|work_meal_counter_ready(&d)))
}
fn work_meal_counter(d:&mut Compound,old:i32,point:i32)->Option<i32>{
 if !work_meal_counter_ready(d)||!(0..=1).contains(&point){return None}
 d.insert("meal".into(),Tag::Int(3600));
 Some((old.saturating_add(point)).clamp(0,384))
}
pub fn finish_work_meal(h:&mut dyn ServerHost,e:EntityRef,point:i32)->bool{
 if !work_meal_ready(h,e)||!(0..=1).contains(&point){return false}
 let holder=Holder::Entity(e.id());
 let Ok((old,next))=h.transaction(|h,_|{
  let old=FAVOR.get_existing(h,holder).map_err(|_|())?.unwrap_or(0);
  let mut d=FAVOR_CD.get_existing(h,holder).map_err(|_|())?.unwrap_or_default();
  let next=work_meal_counter(&mut d,old,point).ok_or(())?;
  FAVOR_CD.set(h,holder,d).map_err(|_|())?;
  if next!=old{FAVOR.set(h,holder,next).map_err(|_|())?;}
  Ok::<(i32,i32),()>((old,next))
 })else{return false};
 if next!=old{update_favor_attributes(h,e,next);true}else{false}
}
// Original HomeMeal cooldown is independent from both WorkMeal and
// OnHomeMeal. FavorabilityManager.apply(Type, point) records zero too.
fn home_meal_counter_ready(d:&Compound)->bool{
 match d.get(&"home_meal".into()){None=>true,Some(Tag::Int(n))=>*n<=0,_=>false}
}
pub fn home_meal_ready(h:&mut dyn ServerHost,e:EntityRef)->bool{
 FAVOR_CD.get_existing(h,Holder::Entity(e.id())).is_ok_and(|d|d.is_none_or(|d|home_meal_counter_ready(&d)))
}
fn home_meal_counter(d:&mut Compound,old:i32,point:i32)->Option<i32>{
 if !home_meal_counter_ready(d)||!(0..=9).contains(&point){return None}
 d.insert("home_meal".into(),Tag::Int(1200));
 Some(old.saturating_add(point).clamp(0,384))
}
pub fn finish_home_meal(h:&mut dyn ServerHost,e:EntityRef,point:i32)->bool{
 let holder=Holder::Entity(e.id());
 let Ok((old,next))=h.transaction(|h,_|{
  let old=FAVOR.get_existing(h,holder).map_err(|_|())?.unwrap_or(0);
  let mut d=FAVOR_CD.get_existing(h,holder).map_err(|_|())?.unwrap_or_default();
  let next=home_meal_counter(&mut d,old,point).ok_or(())?;
  FAVOR_CD.set(h,holder,d).map_err(|_|())?;
  if next!=old{FAVOR.set(h,holder,next).map_err(|_|())?;}
  Ok::<(i32,i32),()>((old,next))
 })else{return false};
 if next!=old{update_favor_attributes(h,e,next);true}else{false}
}
#[test]fn original_home_meal_independent_cooldown_even_zero(){
 let mut d:Compound=[("meal".into(),Tag::Int(3600)),("on_home_meal".into(),Tag::Int(24000))].into();
 assert!(home_meal_counter_ready(&d));assert_eq!(home_meal_counter(&mut d,100,0),Some(100));
 assert_eq!(d.get(&"home_meal".into()),Some(&Tag::Int(1200)));
 assert_eq!(d.get(&"meal".into()),Some(&Tag::Int(3600)));assert!(!home_meal_counter_ready(&d));
 d.insert("home_meal".into(),Tag::Int(0));assert_eq!(home_meal_counter(&mut d,383,4),Some(384));
 assert!(CD_KEYS.contains(&"home_meal")&&CD_KEYS.contains(&"on_home_meal"));
}
// Source STEAL_EDIBLE_BLOCK is independent from the work meal: consuming
// an actual cake bite can grant one point at most once every 3600 ticks.
fn edible_counter(d:&mut Compound,old:i32)->Option<i32>{
 match d.get(&"edible_block".into()){None=>{},Some(Tag::Int(n)) if *n<=0=>{},_=>return None}
 d.insert("edible_block".into(),Tag::Int(3600));
 Some(old.saturating_add(1).clamp(0,384))
}
pub(crate) fn finish_edible_block(h:&mut dyn ServerHost,e:EntityRef)->bool{
 let holder=Holder::Entity(e.id());
 let Ok((old,next))=h.transaction(|h,_|{
  let old=FAVOR.get_existing(h,holder).map_err(|_|())?.unwrap_or(0);
  let mut d=FAVOR_CD.get_existing(h,holder).map_err(|_|())?.unwrap_or_default();
  let next=edible_counter(&mut d,old).ok_or(())?;
  FAVOR_CD.set(h,holder,d).map_err(|_|())?;
  if next!=old{FAVOR.set(h,holder,next).map_err(|_|())?;}
  Ok::<(i32,i32),()>((old,next))
 })else{return false};
 if next!=old{update_favor_attributes(h,e,next);true}else{false}
}
#[test]fn edible_block_has_own_persistent_cooldown(){
 let mut d=Compound::default();d.insert("meal".into(),Tag::Int(2700));
 assert_eq!(edible_counter(&mut d,63),Some(64));
 assert_eq!(d.get(&"meal".into()),Some(&Tag::Int(2700)));
 assert_eq!(d.get(&"edible_block".into()),Some(&Tag::Int(3600)));
 assert_eq!(edible_counter(&mut d,64),None);
 d.insert("edible_block".into(),Tag::Int(0));
 assert_eq!(edible_counter(&mut d,384),Some(384));
 assert_eq!(d.get(&"edible_block".into()),Some(&Tag::Int(3600)));
}
#[test]fn work_meal_zero_point_keeps_persisted_counter(){
 let mut d=Compound::default();d.insert("sleep".into(),Tag::Int(10));
 assert_eq!(work_meal_counter(&mut d,63,0),Some(63));
 assert_eq!(d.get(&"meal".into()),Some(&Tag::Int(3600)));
 assert_eq!(d.get(&"sleep".into()),Some(&Tag::Int(10)));
 assert_eq!(work_meal_counter(&mut d,63,1),None);
 d.insert("meal".into(),Tag::Int(0));
 assert_eq!(work_meal_counter(&mut d,63,1),Some(64));
 d.insert("meal".into(),Tag::Int(0));
 assert_eq!(work_meal_counter(&mut d,384,1),Some(384));
 assert_eq!(d.get(&"meal".into()),Some(&Tag::Int(3600)));
}

/// Damage an equipped accessory, removing it when its durability is exhausted.
pub fn wear_bauble(host:&mut dyn ServerHost,id:u32,name:&str,maximum:u32)->bool {
 let limit=bauble_limit(favor(host,id));
 let Ok(mut data)=storage(host,id) else{return false};
 let Some(key)=Identifier::parse_namespaced(name).and_then(|i|host.item_key(&i)) else{return false};
 for i in BAUBLE_INDEX..BAUBLE_INDEX+limit {
  let Some(mut stack)=peek(&data,i) else{continue};
  if stack.item()!=key {continue}
  let damage=stack.damage().saturating_add(1);
  data[i]=if damage>=maximum {None} else {
   stack.set_damage(damage);
   Some((ItemResource::of(&stack),stack.count()))
  };
  return BAG.set(host,Holder::Entity(id),data).is_ok();
 }
 false
}

// Source BaubleItemHandler.fireEvent walks the sorted accessory slots and
// stops at the first successful protection, not at a hardcoded item priority.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum ReviveKind { Totem, Elixir }
fn revive_kind(id:&str,count:u32,damage:u32)->Option<ReviveKind>{
 if count==0{return None}
 match id{
  "minecraft:totem_of_undying"=>Some(ReviveKind::Totem),
  "touhou_little_maid:ultramarine_orb_elixir" if count==1&&damage<6=>Some(ReviveKind::Elixir),
  _=>None,
 }
}
fn first_revive(rows:impl IntoIterator<Item=(usize,ReviveKind)>,limit:usize)->Option<(usize,ReviveKind)>{
 rows.into_iter().filter(|(i,_)|(BAUBLE_INDEX..BAUBLE_INDEX+limit.min(BAUBLE_COUNT)).contains(i)).min_by_key(|(i,_)|*i)
}
fn revive_cost(kind:ReviveKind,count:u32,damage:u32)->Option<(u32,u32)>{
 match kind{
  ReviveKind::Totem if count>0=>Some((count-1,damage)),
  ReviveKind::Elixir if count==1&&damage<6=>Some((u32::from(damage+1<6),damage+1)),
  _=>None
 }
}
const TOTEM_EFFECTS:[(&str,i32,i32);3]=[("minecraft:regeneration",900,1),("minecraft:absorption",100,1),("minecraft:fire_resistance",800,0)];
fn permits_revive(tagged:Option<bool>)->bool{tagged==Some(false)}
fn revive_plan(h:&dyn Host,old:&StackList<ItemResource>,limit:usize)->Option<(ReviveKind,StackList<ItemResource>)>{
 let (index,kind)=first_revive((BAUBLE_INDEX..BAUBLE_INDEX+limit.min(BAUBLE_COUNT)).filter_map(|i|{
  let stack=peek(old,i)?;
  Some((i,revive_kind(&stack.item().id(h),stack.count(),stack.damage())?))
 }),limit)?;
 let mut stack=peek(old,index)?;
 let (count,damage)=revive_cost(kind,stack.count(),stack.damage())?;
 let mut next=old.clone();
 next[index]=if count==0{None}else{
  stack.set_count(count).ok()?;
  if kind==ReviveKind::Elixir{stack.set_damage(damage);}
  Some((ItemResource::of(&stack),count))
 };
 Some((kind,next))
}
/// Source UndyingTotemBauble and ExtraLifeBauble. The native death hook
/// lends the live dying mob; setting positive health before veto is required.
/// Only a committed accessory debit may revive it. If health restoration
/// is refused, the native transaction rolls back and death proceeds.
pub(crate) fn revive_bauble(h:&mut dyn ServerHost,e:EntityRef,damage_type:&str,totem_particle:Option<ParticleKey>,heart:Option<ParticleKey>)->bool{
 let Some(tag)=Identifier::parse_namespaced("minecraft:bypasses_invulnerability").and_then(|k|h.tags().key(&k))else{return false};
 if !permits_revive(h.tags().damage_type_in_tag(damage_type,tag)){return false}
 let Some(li)=h.living(e)else{return false};
 if li.health(h).is_none_or(|v|!v.is_finite()||v>0.){return false}
 let limit=bauble_limit(favor(h,e.id()));
 let holder=Holder::Entity(e.id());
 let Ok(old)=storage(h,e.id())else{return false};
 let Some((kind,next))=revive_plan(h,&old,limit)else{return false};
 let Some(max)=li.max_health(h).filter(|v|v.is_finite()&&*v>=1.)else{return false};
 let effects=if kind==ReviveKind::Totem{
  let Some(keys)=TOTEM_EFFECTS.iter().map(|(name,t,amp)|h.effect_key(name).map(|k|ActiveEffect::new(k,*t,*amp,false,true,true))).collect::<Option<Vec<_>>>()else{return false};
  keys
 }else{Vec::new()};
 // Native ServerHost journals both mob health and entity attachments.
 // Atomic debit + revive; no lost accessory if a health write is refused.
 if h.transaction(|h,_|{
  let current=storage(h,e.id()).map_err(|_|())?;
  if !storage_unchanged(&old,&current){return Err(())}
  BAG.set(h,holder,next).map_err(|_|())?;
  if !li.set_health(h,if kind==ReviveKind::Totem{1.}else{max}){return Err(())}
  Ok::<(),()>(())
 }).is_err(){return false}
 // Remove old effects before applying the original three native effects.
 // Actual entity-event 35 / advancement trigger is not exposed by this SDK.
 if kind==ReviveKind::Totem{
  let _=li.remove_all_effects(h);
  for effect in effects{let _=li.add_effect(h,&effect);}
  let _=e.play_sound(h,"minecraft:item.totem.use",1.,1.);
 }else{let _=e.play_sound(h,"minecraft:block.glass.break",1.,1.);}
 if let (Some(level),Some(p),Some(key))=(e.level(h),e.position(h),if kind==ReviveKind::Totem{totem_particle}else{heart}){
  let _=level.send_particles(h,&ParticleOptions::simple(key),None,[p[0],p[1]+0.8,p[2]],[0.35,0.55,0.35],0.08,if kind==ReviveKind::Totem{30}else{8});
 }
 true
}
#[test]fn original_death_bauble_priority_and_cost(){
 let k=ReviveKind::Totem;let e=ReviveKind::Elixir;let b=BAUBLE_INDEX;
 assert_eq!(first_revive([(b+2,e),(b,k)],10),Some((b,k)));
 assert_eq!(first_revive([(b+1,k),(b,e)],10),Some((b,e)));
 assert_eq!(first_revive([(b+10,k),(b-1,e)],10),None);
 assert_eq!(first_revive([(b+10,k)],20),Some((b+10,k)));
 assert_eq!(revive_cost(k,1,0),Some((0,0)));assert_eq!(revive_cost(k,2,0),Some((1,0)));
 assert_eq!(revive_cost(e,1,4),Some((1,5)));assert_eq!(revive_cost(e,1,5),Some((0,6)));assert_eq!(revive_cost(e,1,6),None);
 assert_eq!(revive_kind("minecraft:totem_of_undying",1,0),Some(k));
 assert_eq!(revive_kind("minecraft:totem_of_undying",0,0),None);
 assert_eq!(revive_kind("touhou_little_maid:ultramarine_orb_elixir",1,6),None);
 assert_eq!(revive_kind("minecraft:apple",1,0),None);
 assert!(permits_revive(Some(false)));assert!(!permits_revive(Some(true)));assert!(!permits_revive(None));
 assert_eq!(TOTEM_EFFECTS,[("minecraft:regeneration",900,1),("minecraft:absorption",100,1),("minecraft:fire_resistance",800,0)]);
}

#[test]fn native_accessory_inventory_plan_preserves_unselected_and_locked_slots(){
 use mod_api::prelude::ItemsHost;
 let mut h=mod_api::testing::FakeHost::new();
 let id=Identifier::parse_namespaced("minecraft:totem_of_undying").unwrap();
 let elixir=Identifier::parse_namespaced("touhou_little_maid:ultramarine_orb_elixir").unwrap();
 h.registries.resolve_items([id.clone(),elixir.clone()]).unwrap();
 let totem=super::maid_items::tagged(&h,ItemStack::of(h.item_key(&id).unwrap()),[("test".into(),Tag::Int(42))].into()).unwrap();
 let mut orb=super::maid_items::tagged(&h,ItemStack::of(h.item_key(&elixir).unwrap()),[("test".into(),Tag::Int(7))].into()).unwrap();
 orb.set_damage(4);
 assert!(accepts(&h,&Slot::Bag(BAUBLE_INDEX),&totem));
 let mut old:StackList<ItemResource>=vec![None;BAUBLE_INDEX+BAUBLE_COUNT];
 old[0]=Some((ItemResource::of(&totem),1)); // ordinary inventory must not revive
 old[BAUBLE_INDEX+1]=Some((ItemResource::of(&orb),1));
 old[BAUBLE_INDEX+2]=Some((ItemResource::of(&totem),1));
 old[BAUBLE_INDEX+10]=Some((ItemResource::of(&totem),1));
 let (kind,next)=revive_plan(&h,&old,10).unwrap();
 assert_eq!(kind,ReviveKind::Elixir);
 let mut worn=orb.clone();worn.set_damage(5);
 assert_eq!(peek(&next,BAUBLE_INDEX+1),Some(worn));
 assert_eq!(peek(&next,BAUBLE_INDEX+2),Some(totem.clone()));
 assert_eq!(peek(&next,0),Some(totem.clone()));
 assert_eq!(peek(&next,BAUBLE_INDEX+10),Some(totem.clone()));
 let (_,next)=revive_plan(&h,&next,10).unwrap();
 assert!(peek(&next,BAUBLE_INDEX+1).is_none());
 let (kind,next)=revive_plan(&h,&next,10).unwrap();
 assert_eq!(kind,ReviveKind::Totem);assert!(peek(&next,BAUBLE_INDEX+2).is_none());
 assert!(revive_plan(&h,&next,10).is_none());
 assert!(revive_plan(&h,&next,20).is_some());
}

/// Apply the creative substitute jizo to an owned maid, consuming one item.
pub fn apply_jizo(host:&mut dyn ServerHost,e:EntityRef,p:PlayerRef,hand:Hand)->bool {
 let place=ItemPlace::PlayerHand{player:p.uuid(),hand};
 let Some(stack)=place.stack(host) else{return false};
 if stack.item().id(host)!="touhou_little_maid:substitute_jizo" {return false}
 if e.permanently_invulnerable(host)!=Some(false) {return true}
 let resource=ItemResource::of(&stack);
 let creative=p.has_infinite_materials(host)==Some(true);
 host.transaction(|h,tx|{
  if !creative && place.extract(h,tx,&resource,1)!=1 {return Err(())}
  if !e.set_invulnerable(h,true) {return Err(())}
  Ok::<(),()>(())
 }).is_ok()
}

/// Simulate an exact-component insertion without modifying the world.
pub(crate) fn pickup_plan(host:&dyn Host,data:&StackList<ItemResource>,stack:&ItemStack)->Option<(StackList<ItemResource>,u32)>{
 if !super::maid_bag_rules::allows(host,stack){return None}
 let cap=local_capacity(host,data);
 let resource=ItemResource::of(stack);
 let mut next=data.clone();
 let left=insert_local(&mut next,cap,&resource,stack.count(),stack_limit(host,stack),|r|r.matches(stack));
 (left<stack.count()).then_some((next,left))
}
pub(crate) fn pickup_candidate(host:&mut dyn ServerHost,e:EntityRef)->Option<ItemStack>{
 let Some(item)=host.item_entity(e)else{return arrow_candidate(host,e)};
 if item.pickup_delay(host).is_none_or(|n|n>0)||item.target(host).is_some(){return None}
 let stack=item.stack(host)?;
 if is_fairy_power(host,&stack)||!super::maid_bag_rules::allows(host,&stack){return None}
 Some(stack)
}
fn arrow_candidate(h:&mut dyn ServerHost,e:EntityRef)->Option<ItemStack>{
 let kind=e.kind(h)?.id(h);
 if !matches!(kind.as_str(),"minecraft:arrow"|"minecraft:spectral_arrow")||e.is_alive(h)==Some(false){return None}
 let projectile=h.projectile(e)?;
 if projectile.pickup(h)!=Some(ArrowPickup::Allowed){return None}
 let data=e.nbt(h)?;
 let shake=match data.get(&"shake".into()){Some(Tag::Byte(n))=>*n as u8,_=>return None};
 if !xp::arrow_ready(shake,matches!(data.get(&"inGround".into()),Some(Tag::Byte(1))),e.no_physics(h)==Some(true)){return None}
 let Tag::Compound(saved)=data.get(&"item".into())? else{return None};
 let stack=ItemStack::from_nbt(h,saved)?;
 (stack.count()==1&&super::maid_bag_rules::allows(h,&stack)).then_some(stack)
}
pub(crate) fn pickup_fits(host:&dyn ServerHost,data:&StackList<ItemResource>,stack:&ItemStack)->bool{
 if !super::maid_bag_rules::allows(host,stack){return false}
 let cap=local_capacity(host,data);let max=stack_limit(host,stack);
 bag_indices(cap).any(|i|match data.get(i).and_then(Option::as_ref){
  None=>true,Some((r,n))=>*n<max&&r.matches(stack)
 })
}
pub(crate) fn pickup_visible(host:&dyn ServerHost,l:LevelRef,maid:EntityRef,item:EntityRef)->bool{
 let (Some(a),Some(mut b))=(maid.eye_position(host),item.position(host))else{return false};
 b[1]+=0.125;
 l.line_of_sight(host,a,b)==Some(true)||l.clip(host,a,b,ClipBlock::Collider,ClipFluid::None).is_some_and(|v|v.miss)
}
/// Preserve overflow and the exact item stack; never touch a reserved drop.
pub(crate) fn collect_dropped(host:&mut dyn ServerHost,maid:EntityRef,e:EntityRef,radius:f64,magnet:bool)->bool{
 let (Some(a),Some(b),Some(l))=(maid.position(host),e.position(host),maid.level(host))else{return false};
 if e.level(host)!=Some(l)||!pickup_items(host,maid.id())||!super::maid_pickup::in_contact(a,b,radius,magnet){return false}
 if !magnet&&!pickup_visible(host,l,maid,e){return false}
 let Some(stack)=pickup_candidate(host,e)else{return false};
 let Ok(data)=storage(host,maid.id())else{return false};
 let Some((next,left))=pickup_plan(host,&data,&stack)else{return false};
 let item=host.item_entity(e);
 if item.is_none(){
  if left!=0||!matches!(host.transaction_lifecycle(),TransactionLifecycle::None){return false}
  let (Some(maid_uuid),Some(arrow_uuid))=(maid.uuid(host),e.uuid(host))else{return false};
  let result=host.transaction(|h,_|{
   if h.entity(maid.id()).and_then(|v|v.uuid(h))!=Some(maid_uuid)||h.entity(e.id()).and_then(|v|v.uuid(h))!=Some(arrow_uuid)||
    !arrow_candidate(h,e).is_some_and(|v|v.count()==stack.count()&&ItemResource::of(&stack).matches(&v)){return Err(())}
   let data=storage(h,maid.id()).map_err(|_|())?;
   let (next,left)=pickup_plan(h,&data,&stack).ok_or(())?;if left!=0{return Err(())}
   BAG.set(h,Holder::Entity(maid.id()),next).map_err(|_|())?;
   if !e.discard(h){return Err(())}Ok::<(),()>(())
  });
  if result.is_ok(){maid.play_sound(host,"minecraft:entity.item.pickup",0.2,1.4);return true}return false
 }
 let item=item.unwrap();
 if BAG.set(host,Holder::Entity(maid.id()),next).is_err(){return false}
 let removed=if left==0{e.discard(host)}else{with_count(&stack,left).is_some_and(|s|item.set_stack(host,s)==Ok(true))};
 if removed{maid.play_sound(host,"minecraft:entity.item.pickup",0.2,1.4);true}
 else{let _=BAG.set(host,Holder::Entity(maid.id()),data);false}
}
/// Collect nearby drops; keep the existing equipped-magnet reach.
pub fn magnet_pickup(host:&mut dyn ServerHost,e:EntityRef) {
 if !pickup(host,e.id()){return}
 let magnet=has_bauble(host,e.id(),"touhou_little_maid:item_magnet_bauble");
 let radius=if magnet{6.}else{1.5};
 let (Some(pos),Some(level))=(e.position(host),e.level(host))else{return};
 let Some(near)=level.entities_in(host,pos.map(|x|x-radius),pos.map(|x|x+radius))else{return};
 let Some(mode)=pickup_mode(host,e.id())else{return;};
 let allow_items=mode.items();let allow_xp=mode.experience();
 for entity in near{
  if host.item_entity(entity).is_some(){
   if allow_xp&&power_snapshot(host,entity).is_some(){let _=collect_experience(host,e,entity,radius,magnet);}
   else if allow_items{let _=collect_dropped(host,e,entity,radius,magnet);}
  }else if allow_items&&entity.kind(host).is_some_and(|k|matches!(k.id(host).as_str(),"minecraft:arrow"|"minecraft:spectral_arrow")){let _=collect_dropped(host,e,entity,radius,magnet);}
 }
 if allow_xp {
  // Query only the maid contact box; not a world-wide XP scan.
  let mut orbs=host.experience_orbs(level.dimension_id(),pos.map(|x|x-radius),pos.map(|x|x+radius));
  orbs.sort_by(|a,b|{let d=|p:[f64;3]|(0..3).map(|i|(p[i]-pos[i]).powi(2)).sum::<f64>();d(a.position).total_cmp(&d(b.position))});
  for orb in orbs.into_iter().take(12){if let Some(ent)=host.entity(orb.id){let _=collect_experience(host,e,ent,radius,magnet);}}
 }
}
/// Exact native orb metadata, not a guessed value from its kind.
fn orb_snapshot(h:&dyn ServerHost,l:LevelRef,e:EntityRef)->Option<ExperienceOrb>{
 let pos=e.position(h)?;
 if e.level(h)!=Some(l)||e.kind(h).is_none_or(|k|k.id(h)!="minecraft:experience_orb")||
    e.tick_count(h).is_none_or(|n|n<=2)||pos.iter().any(|v|!v.is_finite()){return None}
 h.experience_orbs(l.dimension_id(),pos.map(|x|x-0.3),pos.map(|x|x+0.3)).into_iter()
  .find(|x|x.id==e.id()&&x.value>0&&x.count>0)
}
fn is_fairy_power(h:&dyn Host,s:&ItemStack)->bool{s.item().id(h)=="touhou_little_maid:power_point"&&super::maid_items::int_tag(&super::maid_items::sub(h,s),"fairy_orb")==Some(1)}
fn power_snapshot(h:&dyn ServerHost,e:EntityRef)->Option<ItemStack>{let item=h.item_entity(e)?;if item.target(h).is_some()||item.pickup_delay(h).is_none_or(|n|n>0){return None}let s=item.stack(h)?;(is_fairy_power(h,&s)&&s.count()>0&&s.count()<=64).then_some(s)}
enum ExperienceDrop{Orb(ExperienceOrb),Power(ItemStack)}
impl ExperienceDrop{
 fn value_count(&self)->(i32,u32){match self{Self::Orb(o)=>(o.value,o.count),Self::Power(s)=>(xp::fairy_power_xp(s.count()).unwrap_or(0),1)}}
 fn matches(&self,other:&Self)->bool{match(self,other){(Self::Orb(a),Self::Orb(b))=>a.id==b.id&&a.value==b.value&&a.count==b.count&&a.position==b.position,(Self::Power(a),Self::Power(b))=>a.count()==b.count()&&ItemResource::of(a).matches(b),_=>false}}
}
fn experience_snapshot(h:&dyn ServerHost,l:LevelRef,e:EntityRef)->Option<ExperienceDrop>{if e.level(h)!=Some(l){return None}orb_snapshot(h,l,e).map(ExperienceDrop::Orb).or_else(||power_snapshot(h,e).map(ExperienceDrop::Power))}
pub(crate) fn xp_candidate(h:&mut dyn ServerHost,l:LevelRef,maid:EntityRef,orb:EntityRef)->bool{
 pickup_xp(h,maid.id())&&experience_snapshot(h,l,orb).is_some()
}
fn mending_allowed(h:&dyn Host,stack:&ItemStack)->bool{
 if stack.damage()==0||!stack.enchantments().iter().any(|(id,n)|id=="minecraft:mending"&&*n>0){return false}
 let Some(key)=Identifier::parse_namespaced("touhou_little_maid:maid_mending_blocklist_item").and_then(|id|h.tags().key(&id))else{return false};
 h.tags().is_in_tag(stack.item(),key)==Some(false)
}
/// One native orb count, one random eligible worn stack. All fallible
/// journalled writes happen before the unjournalled count setter, which is
/// the final operation of a root-only transaction. No nested abort can
/// roll back earned XP while retaining the orb decrement.
pub(crate) fn collect_experience(h:&mut dyn ServerHost,maid:EntityRef,orb:EntityRef,radius:f64,magnet:bool)->bool{
 if !matches!(h.transaction_lifecycle(),TransactionLifecycle::None)||!pickup_xp(h,maid.id())||
    super::owner_id(h,maid.id()).is_none()||h.living(maid).and_then(|l|l.alive(h))!=Some(true){return false}
 let (Some(a),Some(b),Some(l))=(maid.position(h),orb.position(h),maid.level(h))else{return false};
 if !super::maid_pickup::in_contact(a,b,radius,magnet)||(!magnet&&!pickup_visible(h,l,maid,orb)){return false}
 let Some(before)=experience_snapshot(h,l,orb)else{return false};let Some(orb_uuid)=orb.uuid(h)else{return false};
 let (value,count)=before.value_count();
 let Some(maid_uuid)=maid.uuid(h)else{return false};
 let Some(old_xp)=experience(h,maid.id())else{return false};
 let Ok(data)=storage(h,maid.id())else{return false};
 let mut eligible=Vec::new();
 for slot in EQ{let place=Slot::Place(ItemPlace::Equipment{entity:maid.id(),slot});if let Some(s)=read(h,&data,&place).filter(|s|mending_allowed(h,s)){eligible.push((place,s));}}
 // Source P-point pickup uses the broader actual maid capability; XP
 // orbs repair only worn gear and baubles. Never repair the owner's ender chest.
 if matches!(before,ExperienceDrop::Power(_)){for i in bag_indices(local_capacity(h,&data)){if let Some(s)=peek(&data,i).filter(|s|mending_allowed(h,s)){eligible.push((Slot::Bag(i),s));}}}
 let limit=bauble_limit(favor(h,maid.id()));
 for i in BAUBLE_INDEX..BAUBLE_INDEX+limit{if let Some(s)=peek(&data,i).filter(|s|mending_allowed(h,s)){eligible.push((Slot::Bag(i),s));}}
 let selected=if eligible.is_empty(){None}else{
  let Some(n)=l.with_random(h,|r|r.next_int_bound(eligible.len()as i32).ok()).flatten()else{return false};
  eligible.get(n as usize).cloned()
 };
 let repair=selected.as_ref().map_or(0,|(_,s)|ItemResource::of(s).durability_to_repair_from_xp(h,value as u32));
 let damage=selected.as_ref().map_or(0,|(_,s)|s.damage());
 let Some(plan)=xp::plan(old_xp,value,count,damage,repair)else{return false};
 let holder=Holder::Entity(maid.id());
 let result=h.transaction(|h,tx|{
  if h.entity(maid.id()).and_then(|e|e.uuid(h))!=Some(maid_uuid)||h.entity(orb.id()).and_then(|e|e.uuid(h))!=Some(orb_uuid)||!experience_snapshot(h,l,orb).is_some_and(|o|before.matches(&o))||experience(h,maid.id())!=Some(old_xp){return Err(())}
  let mut storage_now=storage(h,maid.id()).map_err(|_|())?;
  if let Some((ref slot,ref stack))=selected{
   if plan.repair>0{let mut new=stack.clone();new.set_damage(stack.damage()-plan.repair);
    write(h,tx,&mut storage_now,slot,&Some(stack.clone()),&Some(new))?;
    if matches!(slot,Slot::Bag(_)){BAG.set(h,holder,storage_now).map_err(|_|())?;}
   }
  }
  if plan.experience!=old_xp{MAID_XP.set(h,holder,plan.experience).map_err(|_|())?;}
  // Last mutation; no callbacks or fallible work after a successful count setter.
  // Final-count removal is journalled natively; partial setter itself is not.
  match plan.orb{OrbChange::Discard=>if !orb.discard(h){return Err(())},
   OrbChange::Decrement(count)=>if !matches!(before,ExperienceDrop::Orb(_))||!h.set_experience_orb(l.dimension_id(),orb.id(),None,Some(count),None){return Err(())}}
  Ok::<(),()>(())
 });
 if result.is_ok(){maid.play_sound(h,"minecraft:entity.experience_orb.pickup",0.35,1.2);true}else{false}
}

pub static FAVOR:AttachmentType<i32>=AttachmentType{
 namespace:"touhou_little_maid",name:"favorability",default:||0,
 codec:Some(AttachmentCodec{
  encode:|v|Ok([("points".into(),Tag::Int(*v))].into()),
  decode:|d|match d.get(&"points".into()){Some(Tag::Int(v))=>Ok((*v).clamp(0,384)),_=>Err(AttachmentError::Decode)}
 }),copy_on_death:false,sync:false
};
pub fn favor_stats(points:i32)->(f32,f32) {
 match points {0..=63=>(20.,2.),64..=191=>(30.,3.),192..=383=>(40.,4.),_=>(80.,6.)}
}
pub fn attack_damage(host:&mut dyn ServerHost,e:EntityRef)->f32 {
 let points=FAVOR.get_existing(host,Holder::Entity(e.id())).ok().flatten().unwrap_or(0);
 favor_stats(points).1
}
/// 主手武器自带的攻击力（原版 `attribute_modifiers` 里的 attack_damage 修饰符，
/// 铁剑 +6 / 钻石剑 +7 / 下界合金斧 +10 都在这里，模组武器也覆盖）。
fn weapon_attack(host:&dyn Host,stack:&ItemStack)->f32 {
 let Some(id)=ComponentId::new("minecraft:attribute_modifiers") else{return 0.};
 let Some(Tag::Compound(attrs))=ItemResource::of(stack).value(host,&id) else{return 0.};
 let Some(Tag::List(mods))=attrs.get(&"modifiers".into()) else{return 0.};
 let mut sum=0.;
 for m in mods {
  let Tag::Compound(c)=m else{continue};
  if !matches!(c.get(&"type".into()),Some(Tag::String(s)) if s.to_string_lossy()=="minecraft:attack_damage"){continue}
  let slot_ok=match c.get(&"slot".into()) {
   None=>true,
   Some(Tag::String(s))=>matches!(s.to_string_lossy().as_str(),"mainhand"|"hand"|"any"),
   _=>false,
  };
  if !slot_ok{continue}
  let add_ok=match c.get(&"operation".into()) {
   None=>true,
   Some(Tag::String(s))=>s.to_string_lossy()=="add_value",
   _=>false,
  };
  if !add_ok{continue}
  sum+=tag_num(c.get(&"amount".into()));
 }
 sum
}
fn tag_num(t:Option<&Tag>)->f32 {
 match t {
  Some(Tag::Float(v))=>f32::from_bits(*v),
  Some(Tag::Double(v))=>f64::from_bits(*v) as f32,
  Some(Tag::Int(i))=>*i as f32,
  Some(Tag::Short(i))=>*i as f32,
  Some(Tag::Byte(i))=>*i as f32,
  _=>0.
 }
}
/// 组件读不到时的兜底武器攻击力（原版数值）。
fn weapon_fallback(id:&str)->f32 {
 match id {
  "minecraft:wooden_sword"=>4.,"minecraft:stone_sword"=>5.,"minecraft:iron_sword"=>6.,
  "minecraft:golden_sword"=>4.,"minecraft:diamond_sword"=>7.,"minecraft:netherite_sword"=>8.,
  "minecraft:wooden_axe"=>7.,"minecraft:stone_axe"=>9.,"minecraft:iron_axe"=>9.,
  "minecraft:golden_axe"=>7.,"minecraft:diamond_axe"=>9.,"minecraft:netherite_axe"=>10.,
  "minecraft:trident"=>9.,"minecraft:mace"=>6.,
  _=>0.
 }
}
fn is_undead(kind:&str)->bool {
 matches!(kind,"minecraft:zombie"|"minecraft:husk"|"minecraft:drowned"|"minecraft:zombie_villager"|"minecraft:skeleton"|"minecraft:stray"|"minecraft:bogged"|"minecraft:wither_skeleton"|"minecraft:phantom"|"minecraft:zombified_piglin"|"minecraft:zoglin"|"minecraft:skeleton_horse"|"minecraft:zombie_horse"|"minecraft:wither")
}
fn is_arthropod(kind:&str)->bool {
 matches!(kind,"minecraft:spider"|"minecraft:cave_spider"|"minecraft:silverfish"|"minecraft:endermite"|"minecraft:bee")
}
/// 女仆近战实际伤害：好感基础值 + 主手武器攻击力 + 附魔加成（原版走属性与附魔两条路）。
pub fn attack_damage_of(host:&mut dyn ServerHost,e:EntityRef,target:&str)->f32 {
 let base=attack_damage(host,e);
 let Some(stack)=host.living(e).and_then(|l|l.equipment(host,EquipmentSlot::MainHand)) else{return base};
 let mut dmg=base+{
  let w=weapon_attack(host,&stack);
  if w>0.{w}else{weapon_fallback(&stack.item().id(host))}
 };
 let (undead,arthropod)=(is_undead(target),is_arthropod(target));
 for (name,level) in stack.enchantments() {
  let n=level as f32;
  dmg+=match name.as_str() {
   "minecraft:sharpness"=>n,
   "minecraft:smite" if undead=>n*2.5,
   "minecraft:bane_of_arthropods" if arthropod=>n*2.5,
   _=>0.,
  };
 }
 dmg.max(1.)
}
// Armor modifiers on the trader template may not be synced to the client.
// Read equipped stacks directly, then compensate only for any missing native
// modifier (subtract it when the engine does apply it).
fn armor_fallback(id:&str,i:usize)->(f64,f64){
 let Some(n)=id.strip_prefix("minecraft:")else{return (0.,0.)};
 let material=n.rsplit_once('_').map(|v|v.0).unwrap_or("");
 let (values,tough)=match material{
  "leather"=>([1.,3.,2.,1.],0.),"golden"=>([2.,5.,3.,1.],0.),"chainmail"=>([2.,5.,4.,1.],0.),
  "iron"=>([2.,6.,5.,2.],0.),"diamond"=>([3.,8.,6.,3.],2.),"netherite"=>([3.,8.,6.,3.],3.),
  "turtle"=>([2.,0.,0.,0.],0.),"copper"=>([2.,4.,3.,1.],0.),_=>return (0.,0.)
 };(values[i],tough)
}
fn equipment_armor(h:&dyn Host,e:EntityRef)->[f64;2]{
 let Some(l)=h.living(e)else{return [0.;2]};
 let mut sums=[0.;2];
 for (i,slot) in EQ[..4].iter().enumerate(){
  let Some(stack)=l.equipment(h,*slot)else{continue};
  let mut seen=[false;2];let mut values=[0.;2];
  let resource=ItemResource::of(&stack);
  let attrs=resource.value(h,&ComponentId::new("minecraft:attribute_modifiers").unwrap());
  let entries=match attrs{Some(Tag::Compound(ref c))=>match c.get(&"modifiers".into()){Some(Tag::List(v))=>Some(v),_=>None},Some(Tag::List(ref v))=>Some(v),_=>None};
  if let Some(entries)=entries{for tag in entries{
   let Tag::Compound(c)=tag else{continue};
   let Some(Tag::String(ty))=c.get(&"type".into())else{continue};
   let j=match ty.to_string_lossy().as_str(){"minecraft:armor"=>0,"minecraft:armor_toughness"=>1,_=>continue};
   if let Some(Tag::String(op))=c.get(&"operation".into()){if op.to_string_lossy()!="add_value"{continue}}
   if let Some(Tag::String(slot_group))=c.get(&"slot".into()){
    let group=slot_group.to_string_lossy();let expected=["head","chest","legs","feet"][i];
    if !matches!(group.as_str(),"armor"|"any")&&group!=expected{continue}
   }
   seen[j]=true;values[j]+=f64::from(tag_num(c.get(&"amount".into())));
  }}
  let (a,b)=armor_fallback(&stack.item().id(h),i);
  sums[0]+=if seen[0]{values[0]}else{a};
  sums[1]+=if seen[1]{values[1]}else{b};
 }
 [sums[0].clamp(0.,30.),sums[1].clamp(0.,20.)]
}
pub fn sync_armor(h:&mut dyn ServerHost,e:EntityRef)->i32{
 let desired=equipment_armor(h,e);
 if let Some(l)=h.living(e){for (i,name) in ["minecraft:armor","minecraft:armor_toughness"].into_iter().enumerate(){
  let base=l.attribute_base(h,name).unwrap_or(0.);
  let total=l.attribute_value(h,name).unwrap_or(base);
  let next=(desired[i]-(total-base)).max(0.);
  if (base-next).abs()>0.01{let _=l.set_attribute_base(h,name,next);}
 }}
 desired[0].round() as i32
}
#[test]fn vanilla_armor_totals_are_correct(){
 let set=(0..4).map(|i|armor_fallback(["minecraft:netherite_helmet","minecraft:netherite_chestplate","minecraft:netherite_leggings","minecraft:netherite_boots"][i],i)).fold((0.,0.),|(a,b),(x,y)|(a+x,b+y));
 assert_eq!(set,(20.,12.));assert_eq!(armor_fallback("minecraft:iron_boots",3),(2.,0.));
}
pub fn update_favor_attributes(host:&mut dyn ServerHost,e:EntityRef,points:i32) {
 let (hp,atk)=favor_stats(points);
 if let Some(l)=host.living(e) {
  let _=l.set_attribute_base(host,"minecraft:max_health",hp as f64);
  let _=l.set_attribute_base(host,"minecraft:attack_damage",atk as f64);
  if l.health(host).is_some_and(|h|h>hp){let _=l.set_health(host,hp);}
 }
}

/// 好感度带来的攻击距离加成（原版 LEVEL_*_ATTACK_DISTANCE_PLUS）
pub fn favor_reach(points:i32)->f64 {match favor_level(points){0=>0.,1=>1.,2=>3.,_=>5.}}
/// 好感度带来的横扫范围（原版 LEVEL_*_SWEEP_RANGE）
pub fn favor_sweep(points:i32)->f64 {match favor_level(points){0=>1.,1=>2.,2=>3.,_=>4.}}
pub fn favor_reach_of(host:&mut dyn ServerHost,e:EntityRef)->f64 {
 favor_reach(FAVOR.get_existing(host,Holder::Entity(e.id())).ok().flatten().unwrap_or(0))
}
pub fn favor_sweep_of(host:&mut dyn ServerHost,e:EntityRef)->f64 {
 favor_sweep(FAVOR.get_existing(host,Holder::Entity(e.id())).ok().flatten().unwrap_or(0))
}

/// 好感度来源的独立冷却，对应原版 FavorabilityManager 的 counter。
pub(crate) static FAVOR_CD:AttachmentType<Compound>=AttachmentType{
 namespace:"touhou_little_maid",name:"favor_cooldown",default:Compound::new,
 codec:Some(AttachmentCodec{encode:|d|Ok(d.clone()),decode:|d|Ok(d.clone())}),
 copy_on_death:false,sync:false
};
const CD_KEYS:[&str;11]=["meal","sleep","play","gomoku","death","bookshelf","computer","keyboard","edible_block","on_home_meal","home_meal"];
fn meal_ready(h:&mut dyn ServerHost,e:EntityRef)->bool{favor(h,e.id())<384&&cd_get(h,e.id(),"meal")<=0}
fn cd_get(host:&mut dyn ServerHost,id:u32,key:&str)->i32 {
 let holder=Holder::Entity(id);
 let Ok(Some(d))=FAVOR_CD.get_existing(host,holder) else{return 0};
 match d.get(&key.into()){Some(Tag::Int(n))=>*n,_=>0}
}
fn cd_put(host:&mut dyn ServerHost,id:u32,key:&str,ticks:i32) {
 let holder=Holder::Entity(id);
 let mut d=FAVOR_CD.get_existing(host,holder).ok().flatten().unwrap_or_default();
 d.insert(key.into(),Tag::Int(ticks));
 let _=FAVOR_CD.set(host,holder,d);
}
/// 每 10 tick 由 level tick 调用一次，冷却与游戏时间同步递减。
pub fn favor_tick(host:&mut dyn ServerHost,e:EntityRef) {
 let holder=Holder::Entity(e.id());
 let Ok(Some(mut d))=FAVOR_CD.get_existing(host,holder) else{return};
 if !CD_KEYS.iter().any(|k|matches!(d.get(&(*k).into()),Some(Tag::Int(n)) if *n>0)){return}
 for k in CD_KEYS {
  if let Some(Tag::Int(n))=d.get(&k.into()) {
   let next=(*n-10).max(0);
   if next!=*n {d.insert(k.into(),Tag::Int(next));}
  }
 }
 let _=FAVOR_CD.set(host,holder,d);
}
fn favor_set(host:&mut dyn ServerHost,e:EntityRef,points:i32) {
 let holder=Holder::Entity(e.id());
 if FAVOR.set(host,holder,points).is_ok(){update_favor_attributes(host,e,points);}
}
/// 原版 add：加好感并在升级时同步属性。
pub fn favor_add(host:&mut dyn ServerHost,e:EntityRef,add:i32)->i32 {
 let old=FAVOR.get_existing(host,Holder::Entity(e.id())).ok().flatten().unwrap_or(0);
 let next=(old+add).clamp(0,384);
 favor_set(host,e,next);
 next
}
/// 原版 reduce：扣除时不会跌到当前等级起点以下。
pub fn favor_spend(host:&mut dyn ServerHost,e:EntityRef,dec:i32)->i32 {
 let old=FAVOR.get_existing(host,Holder::Entity(e.id())).ok().flatten().unwrap_or(0);
 let floor=match favor_level(old){0=>0,1=>64,2=>192,_=>384};
 let next=(old-dec).clamp(floor,384);
 favor_set(host,e,next);
 next
}
/// 原版 reduceWithoutLevel：允许掉级，女仆死亡时使用。
pub fn favor_lose(host:&mut dyn ServerHost,e:EntityRef,dec:i32)->i32 {
 let old=FAVOR.get_existing(host,Holder::Entity(e.id())).ok().flatten().unwrap_or(0);
 let next=(old-dec).clamp(0,384);
 favor_set(host,e,next);
 next
}
/// 带冷却的好感度收益（原版 apply），返回是否真的结算。
pub fn favor_apply(host:&mut dyn ServerHost,e:EntityRef,cd:&str,point:i32,cooldown:i32)->bool {
 if cd_get(host,e.id(),cd)>0 {return false}
 let old=favor(host,e.id());let next=(old+point).clamp(0,384);
 if next==old{return false}
 let holder=Holder::Entity(e.id());
 if host.transaction(|h,_|{
  FAVOR.set(h,holder,next).map_err(|_|())?;
  let mut d=FAVOR_CD.get_existing(h,holder).map_err(|_|())?.unwrap_or_default();
  d.insert(cd.into(),Tag::Int(cooldown));
  FAVOR_CD.set(h,holder,d).map_err(|_|())
 }).is_err(){return false}
 update_favor_attributes(host,e,next);
 true
}
/// 女仆死亡扣好感：原版 DEATH 为 -2，冷却 12000。
pub fn favor_on_death(host:&mut dyn ServerHost,e:EntityRef) {
 if cd_get(host,e.id(),"death")>0 {return}
 favor_lose(host,e,2);
 cd_put(host,e.id(),"death",12000);
}
pub fn favor_tool(host:&mut dyn ServerHost,e:EntityRef,p:PlayerRef,hand:Hand)->bool {
 let place=ItemPlace::PlayerHand{player:p.uuid(),hand};
 let Some(stack)=place.stack(host)else{return false};
 let id=stack.item().id(host);
 let op=match id.as_str(){
  "touhou_little_maid:favorability_tool_add"=>1,
  "touhou_little_maid:favorability_tool_reduce"=>-1,
  "touhou_little_maid:favorability_tool_full"=>2,_=>return false
 };
 if p.has_infinite_materials(host)!=Some(true){return true}
 let holder=Holder::Entity(e.id());
 let old=FAVOR.get_existing(host,holder).ok().flatten().unwrap_or(0);
 let step=if p.entity().is_shift_key_down(host)==Some(true){1}else{64};
 let next=if op==2{384}else{(old+op*step).clamp(0,384)};
 if FAVOR.set(host,holder,next).is_ok(){
  update_favor_attributes(host,e,next);
  let _=p.action_bar(host,Text::translate("nclr.touhou_little_maid.favor_gain",vec![Text::literal(next.to_string())]));
  e.play_sound(host,"minecraft:entity.player.levelup",0.5,1.);
 }
 true
}
pub fn restore_favor(host:&mut dyn ServerHost,e:EntityRef) {
 if let Ok(Some(points))=FAVOR.get_existing(host,Holder::Entity(e.id())) {
  update_favor_attributes(host,e,points);
 }
}

// The combat task is independent of affection, like the original task selection.
pub static ATTACK:AttachmentType<bool>=AttachmentType{
 namespace:"touhou_little_maid",name:"attack_mode",default:||false,
 codec:Some(AttachmentCodec{encode:|v|Ok([("attack".into(),Tag::Byte(i8::from(*v)))].into()),decode:|d|match d.get(&"attack".into()){Some(Tag::Byte(v))=>Ok(*v!=0),_=>Err(AttachmentError::Decode)}}),
 copy_on_death:false,sync:false
};
pub fn attacking(host:&mut dyn ServerHost,id:u32)->bool{ATTACK.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or(false)}

/// The same exact-component, stack-limit-aware insertion plan is used by
/// normal harvests and honey's original all-or-nothing capacity check.
fn insert_local<R:Clone>(data:&mut Vec<Option<(R,u32)>>,cap:usize,resource:&R,count:u32,max:u32,compatible:impl Fn(&R)->bool)->u32{
 let mut left=count;
 for i in bag_indices(cap){
  if let Some((r,n))=data.get_mut(i).and_then(Option::as_mut){
   if compatible(r){let take=left.min(max.saturating_sub(*n));*n+=take;left-=take;}
  }
  if left==0{break}
 }
 for i in bag_indices(cap){
  if left==0{break}
  if data.get(i).is_none_or(Option::is_none){
   if data.len()<=i{data.resize(i+1,None);}
   let take=left.min(max);data[i]=Some((resource.clone(),take));left-=take;
  }
 }
 left
}
// Craft output and returned ingredients use the same component-aware stack limits.
pub(crate) fn insert_craft_stack(host:&dyn Host,data:&mut StackList<ItemResource>,cap:usize,stack:&ItemStack)->bool{
 if !super::maid_bag_rules::allows(host,stack){return false}
 let resource=ItemResource::of(stack);
 insert_local(data,cap,&resource,stack.count(),stack_limit(host,stack),|r|r.matches(stack))==0
}
fn plan_exchange<R:Clone>(data:&[Option<(R,u32)>],cap:usize,resource:&R,count:u32,max:u32,compatible:impl Fn(&R)->bool,cost:Option<usize>)->Option<Vec<Option<(R,u32)>>>{
 // Match original honey task: simulate output insertion BEFORE consuming a
 // bottle. A full bag does not collect, even if the bottle could free a slot.
 let mut next=data.to_vec();
 if insert_local(&mut next,cap,resource,count,max,compatible)!=0{return None}
 if let Some(i)=cost {
  if !bag_indices(cap).any(|j|j==i){return None}
  let (r,n)=next.get(i)?.as_ref()?.clone();
  if n==0{return None}
  next[i]=if n>1{Some((r,n-1))}else{None};
 }
 Some(next)
}
pub(crate) fn stack_limit(host:&dyn Host,stack:&ItemStack)->u32{
 let resource=ItemResource::of(stack);
 match resource.value(host,&ComponentId::new("minecraft:max_stack_size").unwrap()){
  Some(Tag::Int(n))=>n.clamp(1,64) as u32,_=>host.max_stack_size(stack.item()).unwrap_or(64).clamp(1,64)
 }
}
pub fn storage_unchanged(a:&StackList<ItemResource>,b:&StackList<ItemResource>)->bool{
 (0..a.len().max(b.len())).all(|i|match(a.get(i).and_then(Option::as_ref),b.get(i).and_then(Option::as_ref)){
  (None,None)=>true,
  (Some((ar,an)),Some((br,bn)))=>an==bn&&ar.matches(br.as_stack()),
  _=>false
 })
}
pub fn plan_local_exchange(host:&dyn Host,data:&StackList<ItemResource>,stack:&ItemStack,cost:Option<&str>)->Option<StackList<ItemResource>>{
 if !super::maid_bag_rules::allows(host,stack){return None}
 let cap=local_capacity(host,data);
 let cost=match cost{
  Some(name)=>Some(bag_indices(cap).find(|&i|peek(data,i).is_some_and(|s|s.item().id(host)==name))?),
  None=>None
 };
 let resource=ItemResource::of(stack);
 plan_exchange(data,cap,&resource,stack.count(),stack_limit(host,stack),|r|r.matches(stack),cost)
}
/// Store harvested items in the equipped backpack, returning any overflow.
pub fn store_loot(host:&mut dyn ServerHost,e:EntityRef,stack:ItemStack)->Option<ItemStack> {
 if !super::maid_bag_rules::allows(host,&stack){return Some(stack)}
 let Ok(mut data)=storage(host,e.id())else{return Some(stack)};
 let cap=peek(&data,PACK_INDEX).as_ref().map_or(9,|s|storage_capacity(host,s));
 if cap==0{return Some(stack)}
 let resource=ItemResource::of(&stack);
 let left=insert_local(&mut data,cap,&resource,stack.count(),stack_limit(host,&stack),|r|r.matches(&stack));
 if left==stack.count(){return Some(stack)}
 if BAG.set(host,Holder::Entity(e.id()),data).is_err(){return Some(stack)}
 with_count(&stack,left)
}
#[test]
fn honey_exchange_refuses_full_bag_and_keeps_reserved_slots(){
 let mut full=vec![Some(("stone",64));109];full[0]=Some(("glass",1));full[36]=Some(("pack",1));full[37]=Some(("bauble",1));
 assert!(plan_exchange(&full,9,&"honey",1,16,|r|*r=="honey",Some(0)).is_none());
 assert_eq!(full[0],Some(("glass",1)));
 full[8]=Some(("honey",15));
 let next=plan_exchange(&full,9,&"honey",1,16,|r|*r=="honey",Some(0)).unwrap();
 assert_eq!(next[0],None);assert_eq!(next[8],Some(("honey",16)));assert_eq!(next[36],full[36]);assert_eq!(next[37],full[37]);
 full[8]=Some(("comb",62));assert!(plan_exchange(&full,9,&"comb",3,64,|r|*r=="comb",None).is_none());assert_eq!(full[8],Some(("comb",62)));
 full[100]=None;let next=plan_exchange(&full,45,&"comb",3,64,|r|*r=="comb",None).unwrap();
 assert_eq!(next[8],Some(("comb",64)));assert_eq!(next[100],Some(("comb",1)));assert_eq!(next[36],full[36]);
}

pub static WORK:AttachmentType<i32>=AttachmentType{
 namespace:"touhou_little_maid",name:"work_mode",default:||0,
 codec:Some(AttachmentCodec{encode:|v|Ok([("mode".into(),Tag::Int(*v))].into()),
 decode:|d|match d.get(&"mode".into()){Some(Tag::Int(v))=>Ok(*v),_=>Err(AttachmentError::Decode)}}),
 copy_on_death:false,sync:false
};
pub fn work_mode(host:&mut dyn ServerHost,id:u32)->usize {
 WORK.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or(0).max(0) as usize
}

pub fn pack_has(host:&mut dyn ServerHost,id:u32,name:&str)->bool {
 let Ok(data)=storage(host,id)else{return false};
 let cap=peek(&data,PACK_INDEX).as_ref().map_or(9,|s|storage_capacity(host,s));
 bag_indices(cap).any(|i|peek(&data,i).is_some_and(|s|s.item().id(host)==name))
}

pub fn pack_take_one(host:&mut dyn ServerHost,id:u32,name:&str)->Option<ItemStack> {
 let mut data=storage(host,id).ok()?;
 let cap=peek(&data,PACK_INDEX).as_ref().map_or(9,|s|storage_capacity(host,s));
 for i in bag_indices(cap) {
  let Some(s)=peek(&data,i)else{continue};
  if s.item().id(host)!=name{continue}
  let one=with_count(&s,1)?;
  let (r,n)=data[i].clone()?;
  data[i]=if n>1{Some((r,n-1))}else{None};
  if BAG.set(host,Holder::Entity(id),data).is_ok(){return Some(one)}
  return None
 }
 None
}

/// Real available arrow stack in original backpack slot order. Return ONE
/// item with all its actual components (including tipped-arrow potion contents).
/// Infinite bows may inspect the same stack without changing inventory.
pub fn pack_arrow(host:&mut dyn ServerHost,id:u32,consume:bool)->Option<ItemStack>{
 let mut data=storage(host,id).ok()?;
 let cap=peek(&data,PACK_INDEX).as_ref().map_or(9,|s|storage_capacity(host,s));
 for i in bag_indices(cap){
  let Some(s)=peek(&data,i)else{continue};
  if !super::range::is_arrow(&s.item().id(host)){continue}
  let one=with_count(&s,1)?;
  if !consume{return Some(one)}
  let(r,n)=data[i].clone()?;data[i]=if n>1{Some((r,n-1))}else{None};
  return BAG.set(host,Holder::Entity(id),data).ok().map(|_|one)
 }
 None
}

pub fn pack_food(host:&mut dyn ServerHost,id:u32)->Option<(String,i32,f32)> {
 let data=storage(host,id).ok()?;
 let cap=peek(&data,PACK_INDEX).as_ref().map_or(9,|s|storage_capacity(host,s));
 for i in bag_indices(cap) {
  let Some(stack)=peek(&data,i)else{continue};
  let Some(n)=food_value(host,&stack)else{continue};
  let Tag::Compound(value)=ItemResource::of(&stack).value(host,&ComponentId::new("minecraft:food")?)? else{continue};
  let sat=match value.get(&"saturation".into()){Some(Tag::Float(v))=>f32::from_bits(*v)/(n*2.),Some(Tag::Double(v))=>f64::from_bits(*v) as f32/(n*2.),_=>0.6};
  return Some((stack.item().id(host),n as i32,sat.max(0.)))
 }
 None
}

// Bound, unlocked vanilla containers only. All transfers are journaled with the maid backpack.
pub fn wireless_tick(h:&mut dyn ServerHost,e:EntityRef,level:LevelRef){
 use super::maid_items::{sub,str_tag,int_tag};
 let limit=bauble_limit(favor(h,e.id()));
 let Ok(data)=storage(h,e.id())else{return};
 let cap=peek(&data,PACK_INDEX).as_ref().map_or(9,|s|storage_capacity(h,s));
 if cap==0{return}
 let Some(at)=e.position(h)else{return};
 for i in BAUBLE_INDEX..BAUBLE_INDEX+limit{
  let Some(module)=peek(&data,i)else{continue};
  if module.item().id(h)!="touhou_little_maid:wireless_io"{continue}
  let d=sub(h,&module);
  if level.dimension().id(h)!=str_tag(&d,"dimension"){continue}
  let (Some(x),Some(y),Some(z))=(int_tag(&d,"chest0"),int_tag(&d,"chest1"),int_tag(&d,"chest2"))else{continue};
  let pos=[x,y,z];
  if (0..3).map(|i|(at[i]-pos[i] as f64).powi(2)).sum::<f64>()>1024.{continue}
  if !level.block(h,pos).is_some_and(|b|matches!(b.id(h).as_str(),"minecraft:chest"|"minecraft:trapped_chest"|"minecraft:barrel"|super::snack_cabinet::ID)){continue}
  let Some(be)=h.block_entity(level,pos)else{continue};
  if be.lock(h).is_some_and(|n|!n.is_empty()) || be.viewers(h).is_none_or(|v|!v.is_empty()){continue}
  let export=int_tag(&d,"export")==Some(1);
  let black=int_tag(&d,"blacklist")==Some(1);
  let filter:Vec<_>=(0..9).filter_map(|i|str_tag(&d,&format!("filter{i}"))).collect();
  if !black&&filter.is_empty(){continue}
  let allowed=|h:&dyn Host,s:&ItemStack|filter.contains(&s.item().id(h))!=black;
  if export {
   let Ok(mut data)=storage(h,e.id())else{return};
   for src in bag_indices(cap){
    let Some(stack)=peek(&data,src)else{continue};if !allowed(h,&stack){continue}
    let resource=ItemResource::of(&stack);
    let moved=h.transaction(|h,tx|{
     let mut left=stack.count();
     for dst in 0..27{if left==0{break}
      let place=ItemPlace::BlockEntity{level,pos,side:None,slot:dst};
      let n=place.insert(h,tx,&resource,left);left=left.saturating_sub(n);
     }
     if left==stack.count(){return Err(())}
     let mut next=data.clone();next[src]=if left>0{Some((resource,left))}else{None};
     BAG.set(h,Holder::Entity(e.id()),next.clone()).map_err(|_|())?;Ok::<_,()>(next)
    });
    if let Ok(next)=moved{data=next}
   }
  }else{
   for src in 0..27{
    let place=ItemPlace::BlockEntity{level,pos,side:None,slot:src};
    let Some(stack)=place.stack(h)else{continue};if !allowed(h,&stack){continue}
    let _=h.transaction(|h,tx|{
     let remaining=store_loot(h,e,stack.clone()).map_or(0,|s|s.count());
     let n=stack.count().saturating_sub(remaining);
     if n==0||place.extract(h,tx,&ItemResource::of(&stack),n)!=n{return Err(())}
     Ok::<(),()>(())
    });
   }
  }
 }
}

#[test]fn inventory_layout_is_save_compatible(){
 assert_eq!(bag_index(0),0);assert_eq!(bag_index(35),35);assert_eq!(bag_index(36),100);assert_eq!(bag_index(44),108);
 let ids=bag_indices(45).collect::<Vec<_>>();assert_eq!(ids.len(),45);assert!(!ids.contains(&PACK_INDEX));assert!(ids.iter().all(|i|!((BAUBLE_INDEX..BAUBLE_INDEX+BAUBLE_COUNT).contains(i)||*i>=200)));
 assert_eq!(bag_offset(45,1),36);assert_eq!(bag_offset(33,1),0);
 assert_eq!(bag_indices(9).collect::<Vec<_>>(),(0..9).collect::<Vec<_>>());
}

#[test]fn native_home_meal_cooldown_survives_nbt_and_expires_at_1200(){
 let mut h=mod_api::testing::FakeHost::new();
 h.level.entity(801,"minecraft:villager").living=true;
 let e=(&h as &dyn ServerHost).entity(801).unwrap();let holder=Holder::Entity(801);
 FAVOR_CD.set(&mut h as &mut dyn ServerHost,holder,[("meal".into(),Tag::Int(3600)),("on_home_meal".into(),Tag::Int(24000))].into()).unwrap();
 assert!(home_meal_ready(&mut h,e));assert!(!finish_home_meal(&mut h,e,0));
 assert!(!home_meal_ready(&mut h,e));
 let saved=h.attachments.to_nbt();h.attachments=mod_api::Attachments::from_nbt(saved);
 assert!(!home_meal_ready(&mut h,e));
 for _ in 0..119{favor_tick(&mut h,e);}
 assert!(!home_meal_ready(&mut h,e));favor_tick(&mut h,e);
 assert!(home_meal_ready(&mut h,e));
 let d=FAVOR_CD.get_existing(&mut h as &mut dyn ServerHost,holder).unwrap().unwrap();
 assert_eq!(d.get(&"on_home_meal".into()),Some(&Tag::Int(22800)));
 assert_eq!(d.get(&"meal".into()),Some(&Tag::Int(2400)));
}

#[test]fn furnace_native_slot_restrictions(){
 use mod_api::prelude::ItemsHost;
 let mut h=mod_api::testing::FakeHost::new();
 let ids=["minecraft:bucket","minecraft:stone"].map(|s|Identifier::parse_namespaced(s).unwrap());
 h.registries.resolve_items(ids.clone()).unwrap();
 let [mut bucket,stone]=ids.map(|i|ItemStack::of(h.item_key(&i).unwrap()));
 assert_eq!(super::maid_oven::fuel_capacity(&h,&bucket),1);
 assert!(accepts(&h,&Slot::Bag(super::maid_oven::FUEL),&bucket));
 bucket.set_count(2).unwrap();
 assert!(!accepts(&h,&Slot::Bag(super::maid_oven::FUEL),&bucket));
 assert!(!accepts(&h,&Slot::Bag(super::maid_oven::OUT),&stone));
 assert_eq!(max_for(&h,&Slot::Bag(super::maid_oven::OUT),&stone),0);
}

#[test]fn original_device_bag_mapping_and_wire_isolated(){
 assert_eq!(device_bag_slots().collect::<Vec<_>>(),(25..37).collect::<Vec<_>>());
 for v in [1,2,3]{
  for (i,j) in device_bag_slots().zip(6..18){
   assert_eq!(device_bag_index(v,v,i,18),Some(j));
   assert_eq!(device_bag_index(v,5-v,i,27),None);
   assert_eq!(device_bag_index(v,v,i,j),None);
   for right in [false,true]{
    let button=i32::from(device_bag_button(v,right).unwrap());
    assert_eq!(device_bag_wire(v,2,i,button),Some(right));
    assert_eq!(device_bag_wire(5-v,2,i,button),None);
    for other in [0,1,2,3,4,5].into_iter().filter(|&other|other!=v){assert_eq!(device_bag_wire(other,2,i,button),None);}
    assert_eq!(device_bag_wire(v,0,i,button),None);
    assert!(super::maid_board::cell_from_wire(i,button).is_none());
   }
  }
 }
 for bad in [24,37,42,54,90,usize::MAX]{assert!(device_bag_index(2,2,bad,27).is_none());assert!(device_bag_wire(2,2,bad,0).is_none());}
 assert_eq!(device_kind_id("foreign:tank_backpack"),0);
 assert_eq!(device_kind_id("touhou_little_maid:tank_backpack"),3);
 assert_eq!(device_kind_id("touhou_little_maid:furnace_backpack"),2);
}
#[test]fn device_bag_actual_native_storage_and_transfer(){
 use mod_api::prelude::{ItemsHost,EntitiesHost};
 let mut h=mod_api::testing::FakeHost::new();
 let ids=["minecraft:stone","touhou_little_maid:furnace_backpack","touhou_little_maid:tank_backpack","touhou_little_maid:crafting_table_backpack"].map(|s|Identifier::parse_namespaced(s).unwrap());
 h.registries.resolve_items(ids.clone()).unwrap();
 let [stone,furnace,tank,craft]=ids.map(|i|ItemStack::of(h.item_key(&i).unwrap()));
 h.join(1,10);h.level.entity(20,"minecraft:wandering_trader");
 let e=h.entity(20).unwrap();let holder=Holder::Entity(20);
 assert_eq!(capacity(&h,&furnace),27);assert_eq!(capacity(&h,&tank),18);
 for (view,pack) in [(1,&craft),(2,&furnace),(3,&tank)]{
  let mut data=vec![None;PACK_INDEX+1];
  data[PACK_INDEX]=Some((ItemResource::of(pack),1));
  data[18]=if view!=3{Some((ItemResource::of(&stone),7))}else{None};
  data[6]=Some((ItemResource::of(&stone),4));
  data[17]=Some((ItemResource::of(&stone),2));
  let encoded=encode_bag(&h,&data).unwrap();RAW_BAG.set(&mut h.attachments,holder,encoded).unwrap();
  let mut menu=vec![None;CONTAINER];
  device_bag_snapshot(&h,&data,view,&mut menu);
  assert_eq!(menu[25].as_ref().unwrap().count(),4);
  assert_eq!(menu[36].as_ref().unwrap().count(),2);
  assert!(menu[26..36].iter().all(Option::is_none));
  device_bag_snapshot(&h,&data,5-view,&mut menu);
  assert!(device_bag_slots().all(|i|menu[i].is_none()));
  // Real BAG -> BAG transfer: move one, then remaining, using the
  // same server transaction path as the menu. Preserve legacy overflow.
  assert_eq!(select_or_move(&mut h,1,e,0,0,None,25,view,false),Some(25));
  assert_eq!(select_or_move(&mut h,1,e,0,0,Some(25),36,view,true),Some(25));
  let saved=storage(&mut h,20).unwrap();
  assert_eq!(peek(&saved,6).unwrap().count(),3);assert_eq!(peek(&saved,17).unwrap().count(),3);
  assert_eq!(peek(&saved,18).as_ref().map(ItemStack::count),if view!=3{Some(7)}else{None});
  assert_eq!(select_or_move(&mut h,1,e,0,0,Some(25),36,view,false),None);
  let saved=storage(&mut h,20).unwrap();assert!(peek(&saved,6).is_none());assert_eq!(peek(&saved,17).unwrap().count(),6);
  // Mismatched special page cannot alter the real inventory.
  assert_eq!(select_or_move(&mut h,1,e,0,0,Some(36),25,5-view,false),Some(36));
  assert_eq!(peek(&storage(&mut h,20).unwrap(),17).unwrap().count(),6);
  if view==1{
   // Transfer a genuine stored ingredient to the real crafting grid and
   // return it through the same attachment transaction; no synthetic output.
   assert_eq!(select_or_move(&mut h,1,e,0,0,Some(36),0,view,true),Some(36));
   let saved=storage(&mut h,20).unwrap();
   assert_eq!(peek(&saved,17).unwrap().count(),5);
   assert_eq!(peek(&saved,super::maid_craft::GRID).unwrap().count(),1);
   assert!(peek(&saved,super::maid_craft::OUT).is_none());
   // A nonempty grid alone must also block backpack takeoff.
   let mut grid_only=vec![None;super::maid_craft::OUT+1];
   grid_only[super::maid_craft::GRID]=Some((ItemResource::of(&stone),1));
   assert!(!may_remove(&grid_only,BACKPACK));
   assert_eq!(select_or_move(&mut h,1,e,0,0,Some(0),36,view,false),None);
   let saved=storage(&mut h,20).unwrap();
   assert_eq!(peek(&saved,17).unwrap().count(),6);
   assert!(peek(&saved,super::maid_craft::GRID).is_none());
  }
  // The SDK FakeHost does not implement native player_inventory_slots
  // or the direct player setter. Verify actual slot routing here; the
  // existing production player transfer implementation is unchanged.
  assert!(matches!(slot(1,20,81,capacity(&h,pack),false,0,0,10,view,view),Some(Slot::Place(ItemPlace::PlayerSlot{player:1,slot:0}))));
  assert!(matches!(slot(1,20,80,capacity(&h,pack),false,0,0,10,view,view),Some(Slot::Place(ItemPlace::PlayerSlot{player:1,slot:35}))));
  // Original logical page slots remain ordinary inventory on the main screen.
  assert!(matches!(slot(1,20,23,capacity(&h,pack),false,0,0,10,0,0),Some(Slot::Bag(17))));
  let saved=storage(&mut h,20).unwrap();
  assert_eq!(decode_bag(&h,&encode_bag(&h,&saved).unwrap()).unwrap(),saved);
 }
}

#[cfg(test)]
mod craft_refund_tests{
 use super::*;
 use mod_api::prelude::ItemsHost;
 fn fixture()->(mod_api::testing::FakeHost,ItemStack,ItemStack){
  let mut h=mod_api::testing::FakeHost::new();
  let ids=["minecraft:stone","minecraft:bucket"].map(|s|Identifier::parse_namespaced(s).unwrap());
  h.registries.resolve_items(ids.clone()).unwrap();
  let [stone,bucket]=ids.map(|i|ItemStack::of(h.item_key(&i).unwrap()));
  (h,stone,bucket)
 }
 #[test]fn refund_merges_exact_components_and_preserves_unrelated_slots(){
  let (h,stone,bucket)=fixture();let mut data=vec![None;crate::maid_craft::OUT+1];
  let start=crate::maid_craft::GRID;
  data[0]=Some((ItemResource::of(&bucket),2));
  data[start]=Some((ItemResource::of(&stone),5));
  data[start+3]=Some((ItemResource::of(&bucket),1));
  let mut player=vec![None;36];player[0]=with_count(&stone,62);
  let (after,slots,moved)=plan_craft_refund(&h,&data,&player).unwrap();
  assert_eq!(moved,6);assert_eq!(slots[0].as_ref().unwrap().count(),64);
  assert_eq!(slots[1].as_ref().unwrap().count(),3);
  assert_eq!(slots[2].as_ref().unwrap().item(),bucket.item());
  assert_eq!(peek(&after,0).unwrap().count(),2);
  assert!(after[start..crate::maid_craft::OUT].iter().all(Option::is_none));
  assert_eq!(peek(&data,start).unwrap().count(),5);assert!(player[1].is_none());
 }
 #[test]fn refund_partial_and_full_inventory_keeps_original_grid(){
  let (h,stone,bucket)=fixture();let mut data=vec![None;crate::maid_craft::OUT+1];
  let start=crate::maid_craft::GRID;
  data[start]=Some((ItemResource::of(&stone),5));
  data[start+1]=Some((ItemResource::of(&bucket),1));
  let mut player=vec![with_count(&stone,64);36];player[35]=with_count(&stone,62);
  let (after,slots,moved)=plan_craft_refund(&h,&data,&player).unwrap();
  assert_eq!(moved,2);assert_eq!(slots[35].as_ref().unwrap().count(),64);
  assert_eq!(peek(&after,start).unwrap().count(),3);
  assert_eq!(peek(&after,start+1).unwrap().item(),bucket.item());
  let (unchanged,same,moved)=plan_craft_refund(&h,&after,&slots).unwrap();
  assert_eq!(moved,0);assert!(storage_unchanged(&after,&unchanged));assert!(same_inventory(&same,&slots));
  assert!(plan_craft_refund(&h,&data,&player[..35]).is_none());
 }
 #[test]fn refund_different_components_do_not_merge(){
  let (h,stone,_)=fixture();let mut named=stone.clone();
  let custom:Compound=[("label".into(),Tag::String("original".into()))].into();
  named.set_components([("minecraft:custom_data".into(),Tag::Compound(custom))].into()).unwrap();
  let mut data=vec![None;crate::maid_craft::OUT+1];data[crate::maid_craft::GRID]=Some((ItemResource::of(&named),2));
  let mut player=vec![None;36];player[0]=with_count(&stone,1);
  let (_,slots,moved)=plan_craft_refund(&h,&data,&player).unwrap();
  assert_eq!(moved,2);assert_eq!(slots[0].as_ref().unwrap().count(),1);
  assert!(ItemResource::of(&named).matches(slots[1].as_ref().unwrap()));
 }
}

#[cfg(test)]
mod pack_exchange_tests{
 use super::*;
 use mod_api::prelude::ItemsHost;
 fn fixture()->(mod_api::testing::FakeHost,[ItemStack;5]){
  let mut h=mod_api::testing::FakeHost::new();
  let ids=["touhou_little_maid:maid_backpack_small","touhou_little_maid:maid_backpack_middle","touhou_little_maid:maid_backpack_big","minecraft:stone","touhou_little_maid:tank_backpack"].map(|s|Identifier::parse_namespaced(s).unwrap());
  h.registries.resolve_items(ids.clone()).unwrap();
  let stacks=ids.map(|i|ItemStack::of(h.item_key(&i).unwrap()));
  (h,stacks)
 }
 fn bag(old:&ItemStack)->StackList<ItemResource>{let mut d=vec![None;EXTRA_BAG_START+9];d[PACK_INDEX]=Some((ItemResource::of(old),1));d}
 #[test]fn upgrade_preserves_all_old_bag_and_returns_pack(){
  let (h,[small,_,big,stone,_])=fixture();let mut d=bag(&small);
  d[20]=Some((ItemResource::of(&stone),5));d[BAUBLE_INDEX]=Some((ItemResource::of(&stone),1));
  let (n,p,_)=plan_pack_exchange(&h,&d,Some(&big),&vec![None;36],0).unwrap();
  assert!(ItemResource::of(&big).matches(&peek(&n,PACK_INDEX).unwrap()));assert_eq!(peek(&n,20).unwrap().count(),5);assert_eq!(peek(&n,BAUBLE_INDEX).unwrap().count(),1);
  assert!(ItemResource::of(&small).matches(p[0].as_ref().unwrap()));
 }
 #[test]fn downgrade_returns_excess_including_legacy_extra_cells(){
  let (h,[small,_,big,stone,_])=fixture();let mut d=bag(&big);
  d[20]=Some((ItemResource::of(&stone),2));d[21]=Some((ItemResource::of(&stone),4));d[108]=Some((ItemResource::of(&stone),5));
  let mut p=vec![None;36];p[4]=with_count(&stone,60);
  let (n,p,_)=plan_pack_exchange(&h,&d,Some(&small),&p,0).unwrap();
  assert_eq!(peek(&n,20).unwrap().count(),2);assert!(n[21].is_none()&&n[108].is_none());
  assert_eq!(p[4].as_ref().unwrap().count(),64);assert_eq!(p[1].as_ref().unwrap().count(),5);
  assert!(ItemResource::of(&big).matches(p[0].as_ref().unwrap()));
 }
 #[test]fn shears_returns_pack_and_every_excess_or_refuses_without_loss(){
  let (h,[small,_,big,stone,tank])=fixture();let mut d=bag(&big);d[9]=Some((ItemResource::of(&stone),3));d[8]=Some((ItemResource::of(&stone),4));
  let (n,p,_)=plan_pack_exchange(&h,&d,None,&vec![None;36],0).unwrap();
  assert!(n[PACK_INDEX].is_none()&&n[9].is_none());assert_eq!(peek(&n,8).unwrap().count(),4);assert_eq!(p[1].as_ref().unwrap().count(),3);
  assert!(plan_pack_exchange(&h,&d,None,&vec![with_count(&stone,64);36],0).is_none());assert_eq!(peek(&d,9).unwrap().count(),3);
  let (_,p,w)=plan_pack_exchange(&h,&bag(&tank),Some(&small),&vec![None;36],6000).unwrap();assert_eq!(w,0);assert_eq!(super::super::maid_tank::payload(&h,p[0].as_ref().unwrap()),Some(6000));
  assert!(plan_pack_exchange(&h,&d,Some(&big),&vec![None;36],0).is_none());
  d.resize(201,None);d[200]=Some((ItemResource::of(&stone),1));assert!(plan_pack_exchange(&h,&d,None,&vec![None;36],0).is_none());
 }
 #[test]fn craft_ender_and_furnace_exchange_preserves_owner_and_device_items(){
  let mut h=mod_api::testing::FakeHost::new();
  let ids=["touhou_little_maid:maid_backpack_small","minecraft:stone","touhou_little_maid:crafting_table_backpack","touhou_little_maid:furnace_backpack","touhou_little_maid:ender_chest_backpack"].map(|s|Identifier::parse_namespaced(s).unwrap());
  h.registries.resolve_items(ids.clone()).unwrap();
  let [small,stone,craft,oven,ender]=ids.map(|i|ItemStack::of(h.item_key(&i).unwrap()));
  let mut d=bag(&craft);d.resize(213,None);d[super::super::maid_craft::GRID]=Some((ItemResource::of(&stone),6));d[26]=Some((ItemResource::of(&stone),4));
  let (next,p,w)=plan_pack_exchange(&h,&d,Some(&oven),&vec![None;36],0).unwrap();
  assert_eq!(w,0);assert_eq!(peek(&next,26).unwrap().count(),4);assert!(next[200].is_none());assert!(ItemResource::of(&craft).matches(p[0].as_ref().unwrap()));assert_eq!(p[1].as_ref().unwrap().count(),6);
  let mut d=next;for (i,n) in [(210,4),(211,5),(212,6)]{d[i]=Some((ItemResource::of(&stone),n));}
  let (next,p,_)=plan_pack_exchange(&h,&d,Some(&ender),&vec![None;36],0).unwrap();
  assert!(next[210..=212].iter().all(Option::is_none));assert!(next[26].is_none());assert_eq!(p[1].as_ref().unwrap().count(),19);
  assert_eq!(local_capacity(&h,&next),BASE_BAG);assert_eq!(capacity(&h,&ender),36);
  assert!(plan_pack_exchange(&h,&d,Some(&small),&vec![with_count(&stone,64);36],0).is_none());
  d.resize(223,None);d[220]=Some((ItemResource::of(&stone),1));assert!(plan_pack_exchange(&h,&d,Some(&small),&vec![None;36],0).is_none());
 }
 #[test]fn tank_item_roundtrip_conserves_fluid_and_non_tank_components(){
  use super::super::maid_tank as tank_api;
  let (h,[small,_,_,_,mut tank])=fixture();
  let custom:Compound=[("unrelated".into(),Tag::Int(99))].into();let patch:Compound=[("minecraft:custom_data".into(),Tag::Compound(custom)),("minecraft:damage".into(),Tag::Int(7))].into();
  tank.set_components(patch).unwrap();
  let filled=tank_api::with_payload(&h,&tank,Some(7500)).unwrap();
  let (next,p,w)=plan_pack_exchange(&h,&bag(&small),Some(&filled),&vec![None;36],0).unwrap();
  assert_eq!(w,7500);assert!(ItemResource::of(&small).matches(p[0].as_ref().unwrap()));
  let equipped=peek(&next,PACK_INDEX).unwrap();assert_eq!(tank_api::payload(&h,&equipped),Some(0));
  assert_eq!(status_data(&h,&equipped,"unrelated"),Some(99));assert_eq!(ItemResource::of(&equipped).value(&h,&ComponentId::new("minecraft:damage").unwrap()),Some(Tag::Int(7)));
  let (_,p,w)=plan_pack_exchange(&h,&next,None,&vec![None;36],w).unwrap();assert_eq!(w,0);let returned=p[0].as_ref().unwrap();assert_eq!(tank_api::payload(&h,returned),Some(7500));assert_eq!(status_data(&h,returned,"unrelated"),Some(99));
  assert!(plan_pack_exchange(&h,&bag(&small),Some(&filled),&vec![None;36],1000).is_none());
  assert!(plan_pack_exchange(&h,&bag(&filled),None,&vec![None;36],1000).is_none());
  let (_,_,w)=plan_pack_exchange(&h,&bag(&small),Some(&tank),&vec![None;36],5000).unwrap();assert_eq!(w,5000);
  assert!(plan_pack_exchange(&h,&bag(&small),Some(&filled),&vec![None;36],10001).is_none());
 }
 #[test]fn malformed_or_nonwater_tank_cannot_be_equipped_or_erased(){
  use super::super::maid_tank as tank_api;
  let (h,[small,_,_,_,tank])=fixture();
  for (fluid,amount) in [("minecraft:lava",1000),("minecraft:water",-1),("minecraft:water",10001),("minecraft:empty",1)]{
   let mut bad=tank.clone();
   let t:Compound=[("FluidName".into(),Tag::String(fluid.into())),("Amount".into(),Tag::Int(amount))].into();
   let c:Compound=[("Tanks".into(),Tag::Compound(t))].into();
   bad.set_components([("minecraft:custom_data".into(),Tag::Compound(c))].into()).unwrap();
   assert_eq!(tank_api::payload(&h,&bad),None);
   assert!(plan_pack_exchange(&h,&bag(&small),Some(&bad),&vec![None;36],0).is_none());
   assert!(plan_pack_exchange(&h,&bag(&bad),None,&vec![None;36],0).is_none());
  }
 }
 #[test]fn death_tank_returns_exact_water_and_components_once(){
  use super::super::maid_tank as tank_api;
  let (mut h,[_,_,_,stone,mut tank])=fixture();
  tank.set_components([("minecraft:custom_data".into(),Tag::Compound([("unrelated".into(),Tag::Int(77))].into()))].into()).unwrap();
  h.level.entity(20,"minecraft:wandering_trader");
  let holder=Holder::Entity(20);
  let mut d=bag(&tank);
  d[0]=Some((ItemResource::of(&stone),4));
  let spare=tank_api::with_payload(&h,&tank,Some(1500)).unwrap();
  d[1]=Some((ItemResource::of(&spare),1));
  let raw=encode_bag(&h,&d).unwrap();RAW_BAG.set(&mut h.attachments,holder,raw).unwrap();
  tank_api::WATER.set(&mut h.attachments,holder,7500).unwrap();
  let mut drops=vec![];drop_storage_at(&mut h,20,[0.,64.,0.],&mut drops,true,false);
  assert_eq!(drops.len(),3);
  assert_eq!(drops[0].stack.count(),4);
  assert_eq!(tank_api::payload(&h,&drops[1].stack),Some(1500));
  let returned=&drops[2].stack;
  assert_eq!(tank_api::payload(&h,returned),Some(7500));
  assert_eq!(status_data(&h,returned,"unrelated"),Some(77));
  let (_,_,water)=plan_pack_exchange(&h,&vec![],Some(returned),&vec![None;36],0).unwrap();
  assert_eq!(water,7500);
  assert_eq!(tank_api::WATER.get_existing(&mut h.attachments,holder).unwrap(),None);
  assert!(storage(&mut h,20).unwrap().is_empty());
  drop_storage_at(&mut h,20,[0.,64.,0.],&mut drops,true,false);assert_eq!(drops.len(),3);
 }
 #[test]fn grave_flattened_slot_and_non_equipped_tank_are_never_augmented(){
  use super::super::maid_tank as tank_api;
  let (mut h,[small,_,_,_,tank])=fixture();
  h.level.entity(21,"minecraft:wandering_trader");
  let holder=Holder::Entity(21);
  let filled=tank_api::with_payload(&h,&tank,Some(3000)).unwrap();
  let d=bag(&filled);let raw=encode_bag(&h,&d).unwrap();
  RAW_BAG.set(&mut h.attachments,holder,raw).unwrap();
  tank_api::WATER.set(&mut h.attachments,holder,9000).unwrap();
  let mut drops=vec![];drop_storage_at(&mut h,21,[0.,64.,0.],&mut drops,false,false);
  assert_eq!(drops.len(),1);assert_eq!(tank_api::payload(&h,&drops[0].stack),Some(3000));
  let mut d=bag(&small);d[1]=Some((ItemResource::of(&filled),1));let raw=encode_bag(&h,&d).unwrap();
  RAW_BAG.set(&mut h.attachments,holder,raw).unwrap();
  let mut drops=vec![];drop_storage_at(&mut h,21,[0.,64.,0.],&mut drops,true,false);
  assert_eq!(drops.len(),2);assert_eq!(tank_api::payload(&h,&drops[0].stack),Some(3000));
 }
 #[test]fn death_tank_payload_boundaries_and_conflicting_legacy_state(){
  use super::super::maid_tank as tank_api;
  let (h,[_,_,_,_,tank])=fixture();
  for n in [0,1,9999,10000]{assert_eq!(tank_api::payload(&h,&death_tank_item(&h,&tank,n).unwrap()),Some(n))}
  let stored=tank_api::with_payload(&h,&tank,Some(2000)).unwrap();
  assert_eq!(tank_api::payload(&h,&death_tank_item(&h,&stored,0).unwrap()),Some(2000));
  assert!(death_tank_item(&h,&stored,1).is_none());
  assert!(death_tank_item(&h,&tank,-1).is_none());assert!(death_tank_item(&h,&tank,10001).is_none());
 }
 #[test]fn maid_and_player_pack_cooldowns_expire_at_twenty_ticks(){
  let mut d=PackDelay::default();d.start(1,2,false);assert!(d.blocked(1,3,true));assert!(d.blocked(3,2,false));assert!(!d.blocked(3,2,true));
  for _ in 0..19{d.tick()}assert!(d.blocked(1,2,false));d.tick();assert!(!d.blocked(1,2,false));assert!(d.maid.is_empty()&&d.player.is_empty());
 }
}

#[test]fn original_vanishing_filters_combined_inventory_not_pack_or_device(){
 use mod_api::prelude::ItemsHost;
 let mut h=mod_api::testing::FakeHost::new();
 let id=Identifier::parse_namespaced("minecraft:stone").unwrap();h.registries.resolve_items([id.clone()]).unwrap();
 let plain=ItemStack::of(h.item_key(&id).unwrap());let mut cursed=plain.clone();
 cursed.set_components([("minecraft:enchantments".into(),Tag::Compound([("minecraft:vanishing_curse".into(),Tag::Int(1))].into()))].into()).unwrap();
 let mut d=vec![None;213];
 for i in [0,35,36,37,66,100,108,200,210,212]{d[i]=Some((ItemResource::of(&cursed),1));}
 d[1]=Some((ItemResource::of(&plain),3));
 let pred=|s:&ItemStack|super::tombstone::vanishes_with_tag(s,Some(false));
 let (kept,vanished)=death_storage_stacks(&d,None,true,pred);
 assert!(vanished);assert_eq!(kept.len(),5);assert_eq!(kept[0].count(),3);
 assert!(kept[1..].iter().all(|s|super::tombstone::vanishes_with_tag(s,Some(false))));
 let (all,vanished)=death_storage_stacks(&d,None,false,pred);assert!(!vanished);assert_eq!(all.len(),11);
 let (protected,vanished)=death_storage_stacks(&d,None,true,|s|super::tombstone::vanishes_with_tag(s,Some(true)));assert!(!vanished);assert_eq!(protected.len(),11);
 let all_cursed=vec![Some((ItemResource::of(&cursed),1))];let (none,vanished)=death_storage_stacks(&all_cursed,None,true,pred);assert!(none.is_empty()&&vanished);
}

#[test]
fn vanilla_box_insertion_uses_local_bag_rules_without_deleting_legacy_items(){
 use mod_api::prelude::{ItemsHost,EntitiesHost};
 let mut h=mod_api::testing::FakeHost::new();
 let ids=["minecraft:stone","minecraft:shulker_box","minecraft:purple_shulker_box"]
  .map(|s|Identifier::parse_namespaced(s).unwrap());
 h.registries.resolve_items(ids.clone()).unwrap();
 let [stone,box_item,purple]=ids.map(|i|ItemStack::of(h.item_key(&i).unwrap()));
 h.level.entity(20,"minecraft:wandering_trader");
 let e=h.entity(20).unwrap();
 let mut legacy=vec![None;109];
 legacy[0]=Some((ItemResource::of(&box_item),1));
 legacy[100]=Some((ItemResource::of(&purple),1));
 let holder=Holder::Entity(20);
 let saved=encode_bag(&h,&legacy).unwrap();
 RAW_BAG.set(&mut h.attachments,holder,saved).unwrap();
 for blocked in [&box_item,&purple]{
  for i in [0,8,35,100,108]{assert_eq!(max_for(&h,&Slot::Bag(i),blocked),0);}
  assert!(!pickup_fits(&h,&legacy,blocked));
  assert!(pickup_plan(&h,&legacy,blocked).is_none());
  assert!(plan_local_exchange(&h,&legacy,blocked,None).is_none());
  let mut next=legacy.clone();
  assert!(!insert_craft_stack(&h,&mut next,45,blocked));
  assert!(storage_unchanged(&legacy,&next));
  assert_eq!(store_loot(&mut h,e,blocked.clone()),Some(blocked.clone()));
 }
 assert!(storage_unchanged(&legacy,&storage(&mut h,20).unwrap()));
 assert!(max_for(&h,&Slot::Bag(1),&stone)>0);
 assert!(pickup_fits(&h,&legacy,&stone));
 assert!(pickup_plan(&h,&legacy,&stone).is_some());
 // Existing contents are still visible and may be removed; ordinary
 // player slots and the owner's ender chest are not maid bag cells.
 assert_eq!(peek(&legacy,0),Some(box_item.clone()));
 assert!(max_for(&h,&Slot::Place(ItemPlace::PlayerSlot{player:1,slot:0}),&box_item)>0);
}
