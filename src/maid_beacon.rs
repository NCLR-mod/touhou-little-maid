//! Native source lamp: two physical cells, upper authoritative storage,
//! exact 80-tick effect period, source default power cost and absorption.
use mod_api::*;
use std::sync::{Mutex,OnceLock,atomic::{AtomicU64,Ordering}};
pub const ID:&str="touhou_little_maid:maid_beacon";
pub const MAX:i32=100_000; // 100.000 P; milli-P avoids losing the 0.001 tick cost
pub const COST:i32=1;
pub const EFFECTS:[&str;5]=["minecraft:speed","minecraft:fire_resistance","minecraft:strength","minecraft:resistance","minecraft:regeneration"];
static KEY:OnceLock<ItemKey>=OnceLock::new();
static NEXT:AtomicU64=AtomicU64::new(1);
static BROKEN:Mutex<Vec<(LevelRef,[i32;3])>>=Mutex::new(Vec::new());
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct State{pub effect:i32,pub power:i32,pub overflow:bool,pub instance:i64}
impl Default for State{fn default()->Self{Self{effect:-1,power:0,overflow:false,instance:0}}}
impl State{
 pub fn read(d:&Compound)->Option<Self>{
  let effect=super::maid_items::int_tag(d,"PotionIndex")?;
  let power=super::maid_items::int_tag(d,"StoragePowerMilli")?;
  let overflow=super::maid_items::int_tag(d,"OverflowDelete")?;
  let Tag::Long(instance)=d.get(&"Instance".into())? else{return None};
  if !(-1..=4).contains(&effect)||!(0..=MAX).contains(&power)||!(0..=1).contains(&overflow)||*instance<=0{return None}
  Some(Self{effect,power,overflow:overflow!=0,instance:*instance})
 }
 pub fn data(self)->Compound{[("PotionIndex".into(),Tag::Int(self.effect)),("StoragePowerMilli".into(),Tag::Int(self.power)),("OverflowDelete".into(),Tag::Int(self.overflow as i32)),("Instance".into(),Tag::Long(self.instance))].into()}
}
fn stack_state(h:&dyn Host,s:&ItemStack)->State{
 let Some(Tag::Compound(d))=ItemResource::of(s).value(h,&ComponentId::new("minecraft:custom_data").unwrap())else{return State::default()};if let Some(Tag::Compound(n))=d.get(&"StorageData".into()){State::read(n).unwrap_or_default()}else{State::default()}
}
fn stored(st:State,key:ItemKey)->Option<ItemStack>{let mut s=ItemStack::of(key);let d:Compound=[("StorageData".into(),Tag::Compound(st.data()))].into();s.set_components([("minecraft:custom_data".into(),Tag::Compound(d))].into()).ok()?;Some(s)}
fn next_instance(t:i64)->i64 { ((((t.max(0) as u64).wrapping_mul(0x9e3779b97f4a7c15) ^ NEXT.fetch_add(1,Ordering::Relaxed)) as i64) & i64::MAX).max(1) }
fn at(p:[i32;3],dy:i32)->[i32;3]{[p[0],p[1].saturating_add(dy),p[2]]}
fn part(h:&dyn Host,l:LevelRef,p:[i32;3])->Option<bool>{
 if !l.is_loaded(h,p){return None}let s=l.block_state(h,p)?;if s.block().id(h)!=ID{return None}
 match s.property(&h.block_states(),"position").ok().flatten()?{"down"=>Some(false),"up_n_s"|"up_w_e"=>Some(true),_=>None}
}
fn partner(p:[i32;3],up:bool)->[i32;3]{at(p,if up{-1}else{1})}
pub fn intact(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{part(h,l,p)==Some(true)&&part(h,l,at(p,-1))==Some(false)}
pub fn load(h:&dyn Host,l:LevelRef,p:[i32;3])->Option<State>{if !intact(h,l,p){return None}State::read(&h.block_entity(l,p)?.data(h)?)}
fn space(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{l.is_loaded(h,p)&&l.block(h,p).is_some_and(|b|matches!(b.id(h).as_str(),"minecraft:air"|"minecraft:cave_air"|"minecraft:void_air"))}
fn facing(y:f32)->&'static str{if ((y.rem_euclid(360.)/90.+0.5).floor() as i32)%2==0{"up_n_s"}else{"up_w_e"}}
pub struct Beacon;
#[mod_api::horizon_part]
impl ItemPart for Beacon{
 fn use_on(&self,side:HostSide<'_>,e:&mut UseOnEvent<'_>)->Option<InteractionResult>{
  let HostSide::Server(h)=side else{return Some(InteractionResult::Consume)};
  let p=h.player(e.player)?;let l=p.level(h)?;
  if e.hand!=Hand::Main||p.is_fake(h)!=Some(false)||p.is_spectator(h)!=Some(false)||!matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Creative)){return Some(InteractionResult::Fail)}
  let base=[e.pos[0].saturating_add(e.face[0]),e.pos[1].saturating_add(e.face[1]),e.pos[2].saturating_add(e.face[2])];let up=at(base,1);
  if !space(h,l,base)||!space(h,l,up){return Some(InteractionResult::Fail)}
  let states=[(base,h.block_state_id(&format!("{ID}[position=down]"))?),(up,h.block_state_id(&format!("{ID}[position={}]",facing(p.entity().rotation(h)?[0])))?)];
  let mut st=stack_state(h,e.stack);st.instance=next_instance(l.game_time(h)?);
  let creative=p.has_infinite_materials(h)==Some(true);let place=ItemPlace::Strict(Box::new(ItemPlace::PlayerHand{player:p.uuid(),hand:Hand::Main}));let mut applied=Vec::new();
  let ok=h.transaction(|h,tx|{
   if !creative&&place.extract(h,tx,&ItemResource::of(e.stack),1)!=1{return Err(())}
   for(q,s)in states{if !space(h,l,q){return Err(())}let old=l.block_state(h,q).ok_or(())?;if l.set_block(h,q,s,BlockUpdateFlags::CLIENTS)!=Ok(true){return Err(())}applied.push((q,old,s));}
   if !intact(h,l,up){return Err(())}
   let be=h.block_entity(l,up).ok_or(())?;let d=st.data();if be.replace_data(h,d.clone())!=Ok(true)&&be.data(h).as_ref()!=Some(&d){return Err(())}Ok::<(),()>(())
  }).is_ok();
  if !ok{for(q,old,new)in applied.into_iter().rev(){if l.block_state(h,q)==Some(new){let _=l.set_block(h,q,old,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS|BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS);}}}
  else{let _=p.entity().play_sound(h,"minecraft:block.wood.place",1.,0.85);}
  Some(if ok{InteractionResult::SuccessServer}else{InteractionResult::Fail})
 }
}
pub fn click(h:&mut dyn ServerHost,e:&mut RightClickBlockEvent<'_>)->Option<Flow>{
 let p=h.player(e.click.player)?;let l=p.level(h)?;
 if part(h,l,e.click.pos)!=Some(true){return None}
 *e.cancellation_result=InteractionResult::SuccessServer;
 if p.is_fake(h)==Some(false)&&p.is_spectator(h)==Some(false)&&e.click.hand==Hand::Main{let _=super::maid_beacon_ui::open(h,p,e.click.pos);}
 Some(Flow::Cancel)
}
pub fn tooltip(h:&dyn ClientHost,s:&ItemStack,lines:&mut Vec<(Text,u32)>){if s.item().id(h)==ID{lines.push((Text::literal(format!("P {:.2}",stack_state(h,s).power as f64/1000.)),0xffaaaaaa))}}
fn transfer(st:State,player:i32,inward:bool)->(State,i32){
 let mut new=st;let mut p=player.clamp(0,500);
 // Original transfers require a full 1 P at the source, cap at receiver.
 // Player storage is in hundredths; fractional remainder stays in lamp.
 if inward&&p>=100{let n=100.min((MAX-st.power)/10);new.power+=n*10;p-=n}
 else if !inward&&st.power>=1000{let n=100.min(500-p);new.power-=n*10;p+=n}
 (new,p)
}
pub fn apply(h:&mut dyn ServerHost,l:LevelRef,p:[i32;3],player:PlayerRef,instance:i64,op:u8)->Option<State>{
 let old=load(h,l,p)?;if old.instance!=instance{return None}
 let before=super::altar::points(h,player.uuid());let mut new=old;let mut balance=before;
 match op{0..=4=>new.effect=if old.effect==op as i32{-1}else{op as i32},5=>{(new,balance)=transfer(old,before,true)},6=>{(new,balance)=transfer(old,before,false)},7=>new.overflow=!old.overflow,_=>return None}
 if new==old&&balance==before{return Some(old)}
 let be=h.block_entity(l,p)?;let holder=Holder::Player(player.uuid());
 if balance!=before&&super::altar::POWER.set(h,holder,balance).is_err(){return Some(old)}
 if be.replace_data(h,new.data())!=Ok(true){if balance!=before{let _=super::altar::POWER.set(h,holder,before);}return Some(old)}
 h.block_entity_sync(p);Some(new)
}
fn box_range(p:[i32;3],r:f64)->([f64;3],[f64;3]){let a=p.map(f64::from);(a.map(|x|x-r),a.map(|x|x+1.+r))}
fn pulse(h:&mut dyn ServerHost,l:LevelRef,p:[i32;3],st:&mut State){
 if st.effect>=0&&st.power>=COST{
  if let Some(effect)=h.effect_key(EFFECTS[st.effect as usize]){
   st.power-=COST;let(a,b)=box_range(p,8.);
   if let Some(near)=l.entities_in(h,a,b){for e in near{if e.kind(h).is_some_and(|k|k.id(h)==super::MAID)&&e.is_alive(h)==Some(true){if let Some(li)=h.living(e){let _=li.add_effect(h,&ActiveEffect::new(effect,100,1,true,true,true));}}}}
  }
 }
 let(a,b)=box_range(p,6.);
 if let Some(near)=l.entities_in(h,a,b){for e in near{
  let Some(item)=h.item_entity(e)else{continue};let Some(s)=item.stack(h)else{continue};
  if s.item().id(h)!="touhou_little_maid:power_point"||super::maid_items::int_tag(&super::maid_items::sub(h,&s),"fairy_orb")!=Some(1)||item.target(h).is_some(){continue}
  let gain=(s.count() as i32).saturating_mul(80);let next=st.power.saturating_add(gain);
  if next<=MAX{if e.discard(h){st.power=next;}}
  else if st.overflow{let _=e.discard(h);}
 }}
}
#[mod_api::horizon_part]
impl BlockPart for Beacon{}
#[mod_api::horizon_part]
impl BlockEntityPart for Beacon{
 fn block_entity_ticks(&self,_:&dyn Host,e:&mut BlockEntityTicksEvent<'_>){e.ticks=true}
 fn block_entity_update_tag(&self,e:&mut BlockEntityUpdateTagEvent<'_>)->Option<Compound>{Some(e.entity.nbt.clone())}
 fn pre_remove_side_effects(&self,l:&mut dyn LevelRandomHost,e:&mut PreRemoveSideEffectsEvent<'_>){
  if l.state_block(e.state)!=Some(ID){return}if let(Some(st),Some(k))=(State::read(&e.entity.nbt),KEY.get()){if let Some(s)=stored(st,*k){e.drops.push(s);}}
 }
 fn block_entity_tick(&self,h:&mut dyn ServerHost,e:&mut BlockEntityTickEvent<'_>){
  *e.reply=BlockEntityTickReply::Unchanged;let Some(l)=h.level(h.dimension())else{return};let p=e.pos;let Some(t)=l.game_time(h)else{return};
  if t%10!=0{return}let Some(up)=part(h,l,p)else{return};let q=partner(p,up);if !l.is_loaded(h,q){return}
  if part(h,l,q)!=Some(!up){let mut b=BROKEN.lock().unwrap_or_else(|e|e.into_inner());if b.len()<128&&!b.contains(&(l,p)){b.push((l,p));}return}
  if !up||t%80!=0{return}let Some(mut st)=State::read(&e.entity.nbt)else{return};let before=st;
  pulse(h,l,p,&mut st);
  if st!=before{e.entity.nbt=st.data();*e.reply=BlockEntityTickReply::Changed;h.block_entity_sync(p);}
 }
}
pub fn register(r:&mut dyn Registrar){let k=r.item_key(ID);let _=KEY.set(k);r.item_part(k,Beacon);let ty=r.block_entity_type("maid_beacon").blocks(&[ID]).build();let _=r.block_entity_part(&ty,Beacon);}
pub fn reset(){BROKEN.lock().unwrap_or_else(|e|e.into_inner()).clear();}
pub fn maintain(h:&mut dyn ServerHost,l:LevelRef){
 let points={let mut b=BROKEN.lock().unwrap_or_else(|e|e.into_inner());let mut points=Vec::new();b.retain(|&(level,p)|if level==l{points.push(p);false}else{true});points};
 for p in points{if let Some(up)=part(h,l,p){let q=partner(p,up);if l.is_loaded(h,q)&&part(h,l,q)!=Some(!up){let _=l.destroy_block(h,p,up,None,false);}}}
}
#[test]fn source_cost_and_conservation(){
 let st=State{effect:4,power:MAX-555,overflow:false,instance:1};let (new,p)=transfer(st,500,true);assert_eq!(new.power,MAX-5);assert_eq!(p,445);assert_eq!(new.power+p*10,st.power+5000);
 let (new,p)=transfer(State{power:1002,..st},499,false);assert_eq!((new.power,p),(992,500));
 assert_eq!(transfer(State{power:999,..st},100,false).0.power,999);assert_eq!(transfer(st,99,true),(st,99));
 assert_eq!(COST*900,900);assert_eq!(State::read(&st.data()),Some(st));assert!(State::read(&State::default().data()).is_none());
}

#[test]fn physical_lamp_stack_retains_all_data(){
 use mod_api::prelude::ItemsHost;
 let mut h=mod_api::testing::FakeHost::new();let id=Identifier::parse_namespaced(ID).unwrap();h.registries.resolve_items([id.clone()]).unwrap();let key=h.item_key(&id).unwrap();
 assert_eq!(stack_state(&h,&ItemStack::of(key)),State::default());
 let st=State{effect:2,power:11331,overflow:true,instance:42};let s=stored(st,key).unwrap();assert_eq!(s.count(),1);assert_eq!(stack_state(&h,&s),st);
 assert_eq!(facing(0.),"up_n_s");assert_eq!(facing(90.),"up_w_e");assert_eq!(facing(180.),"up_n_s");assert_eq!(facing(270.),"up_w_e");
 for i in 0..100{assert_ne!(next_instance(i),next_instance(i));}
}
