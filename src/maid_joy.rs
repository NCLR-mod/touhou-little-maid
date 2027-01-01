//! Source BlockBookshelf / BlockComputer / BlockKeyboard / BlockJoy / MaidJoyTask / EntitySit, pinned 8a3ac5e9.
//! Real placed Joy blocks and native one-passenger ephemeral seats. The
//! persistent dimension-scoped block index substitutes for unavailable POI
//! queries. No terrain scanning, chunk loading, or virtual interactive item.
use mod_api::*;
use std::{collections::{HashMap,HashSet},sync::Mutex};
use super::{maid_inventory as inv,maid_schedule::Phase};
pub const IDS:[&str;3]=["touhou_little_maid:bookshelf","touhou_little_maid:computer","touhou_little_maid:keyboard"];
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Joy{Bookshelf,Computer,Keyboard,Gomoku,Picnic}
impl Joy{
 fn wire(self)->i32{match self{Self::Bookshelf=>1,Self::Computer=>2,Self::Keyboard=>3,Self::Gomoku=>4,Self::Picnic=>5}}
 fn from_wire(v:i32)->Option<Self>{match v{1=>Some(Self::Bookshelf),2=>Some(Self::Computer),3=>Some(Self::Keyboard),4=>Some(Self::Gomoku),5=>Some(Self::Picnic),_=>None}}
 fn from_id(id:&str)->Option<Self>{match id {
  "touhou_little_maid:bookshelf"=>Some(Self::Bookshelf),
  "touhou_little_maid:computer"=>Some(Self::Computer),
  "touhou_little_maid:keyboard"=>Some(Self::Keyboard),
  super::physical_gomoku::ID=>Some(Self::Gomoku),
  super::physical_picnic::ID=>Some(Self::Picnic),
  _=>None
 }}
 fn favor_key(self)->&'static str{match self{Self::Bookshelf=>"bookshelf",Self::Computer=>"computer",Self::Keyboard=>"keyboard",Self::Gomoku=>"gomoku",Self::Picnic=>"on_home_meal"}}
 fn height(self)->f64{match self{Self::Bookshelf=>0.375,Self::Computer=>1.,Self::Keyboard=>0.625,Self::Gomoku=>0.1,Self::Picnic=>0.0625}}
 fn yaw_offset(self)->f32{match self{Self::Bookshelf=>-90.,Self::Computer=>180.,Self::Keyboard=>0.,Self::Gomoku=>90.,Self::Picnic=>0.}}
}
pub const KIND:&str="touhou_little_maid:sit";
// Original EntitySit carries its source SIT_TYPE in tracked entity data.
static JOY_KIND:AttachmentType<i32>=AttachmentType{
 namespace:"touhou_little_maid",name:"joy_seat_kind",default:||0,copy_on_death:false,sync:true,
 codec:Some(AttachmentCodec{
  encode:|v|if Joy::from_wire(*v).is_some()||*v==0{Ok([("kind".into(),Tag::Int(*v))].into())}else{Err(AttachmentError::Decode)},
  decode:|d|match d.get(&"kind".into()){Some(Tag::Int(v)) if Joy::from_wire(*v).is_some()||*v==0=>Ok(*v),_=>Err(AttachmentError::Decode)}
 })
};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct JoyVisual{pub(crate) kind:Joy,seat:u32,uuid:Option<u128>,pub(crate) game:u8}
 // The seat is native, ephemeral (set_saved(false)) and cannot preserve a
 // game-result pose beyond a round/ride. Bind both identities to the result.
 static GAME_RESULT:AttachmentType<String>=AttachmentType{
  namespace:"touhou_little_maid",name:"gomoku_seat_result",default:String::new,copy_on_death:false,sync:true,
  codec:Some(AttachmentCodec{
   encode:|v|if v.is_empty()||parse_result(v).is_some(){Ok([("result".into(),Tag::String(v.as_str().into()))].into())}else{Err(AttachmentError::Encode)},
   decode:|d|super::maid_items::str_tag(d,"result").filter(|v|v.is_empty()||parse_result(v).is_some()).ok_or(AttachmentError::Decode)
  })
 };
 fn parse_result(v:&str)->Option<(u128,u128,u8)>{
  let mut p=v.split(':');let m=p.next()?;let s=p.next()?;let g=p.next()?;
  if p.next().is_some()||m.len()!=32||s.len()!=32||!matches!(g,"1"|"2"){return None}
  let (m,s)=(u128::from_str_radix(m,16).ok()?,u128::from_str_radix(s,16).ok()?);
  (m!=0&&s!=0).then_some((m,s,if g=="1"{1}else{2}))
 }
 fn result_for(v:&str,maid:Option<u128>,seat:Option<u128>)->u8{
  parse_result(v).filter(|(m,s,_)|Some(*m)==maid&&Some(*s)==seat).map_or(0,|(_,_,g)|g)
 }
 fn write_result(h:&mut dyn ServerHost,seat:EntityRef,v:String){
  let holder=Holder::Entity(seat.id());
  if GAME_RESULT.get_existing(h,holder).ok().flatten().unwrap_or_default()!=v{let _=GAME_RESULT.set(h,holder,v);}
 }
 pub(crate) fn game_result(h:&mut dyn ServerHost,l:LevelRef,p:[i32;3],maid:EntityRef,result:u8){
  if result>2||board_passenger(h,l,p)!=Some(maid){return}
  let Some(seat)=maid.vehicle(h)else{return};
  let v=if result==0{String::new()}else{
   let (Some(m),Some(s))=(maid.known_uuid(h),seat.known_uuid(h))else{return};
   if m==0||s==0{return}format!("{m:032x}:{s:032x}:{result}")
  };
  write_result(h,seat,v);
 }
 fn clear_game_ride(h:&mut dyn ServerHost,e:EntityRef){
  if let Some(v)=e.vehicle(h).filter(|v|v.kind(h).is_some_and(|k|k.id(h)==KIND)){
   if JOY_KIND.get_existing(h,Holder::Entity(v.id())).ok().flatten()==Some(Joy::Gomoku.wire()){write_result(h,v,String::new());}
  }
 }
pub(crate) fn visual(h:&mut dyn ClientHost,e:EntityRef)->Option<JoyVisual>{
 let v=e.vehicle(h)?;
 if !v.kind(h).is_some_and(|k|k.id(h)==KIND){return None}
 let kind=Joy::from_wire(JOY_KIND.get_existing(h,Holder::Entity(v.id())).ok().flatten()?)?;
 let uuid=v.known_uuid(h);let game=if kind==Joy::Gomoku{let value=GAME_RESULT.get_existing(h,Holder::Entity(v.id())).ok().flatten().unwrap_or_default();result_for(&value,e.known_uuid(h),uuid)}else{0};
 Some(JoyVisual{kind,seat:v.id(),uuid,game})
}

const FILE:&str="joy-bookshelves-v1.dat";
const MAX:usize=16384;
const SPEED:f64=0.6;
const TIMEOUT:i64=200;
type Point=(u8,[i32;3]);
type Bucket=(u8,i32,i32);
fn bucket((d,p):Point)->Bucket{(d,p[0].div_euclid(16),p[2].div_euclid(16))}
#[derive(Default)]struct Index{ready:bool,dirty:bool,revision:u64,entries:HashSet<Point>,buckets:HashMap<Bucket,HashSet<[i32;3]>>,pending:HashMap<Point,bool>}
static INDEX:Mutex<Option<Index>>=Mutex::new(None);
#[derive(Clone,Copy)]struct Seat{level:LevelRef,pos:[i32;3],kind:Joy,yaw:f32,slot:u8,entity:EntityRef,uuid:u128,empty_since:Option<i64>}
static SEATS:Mutex<Option<Vec<Seat>>>=Mutex::new(None);
#[derive(Clone,Copy)]struct Goal{uuid:u128,level:LevelRef,pos:[i32;3],last:i64,until:i64}
static GOALS:Mutex<Option<HashMap<u32,Goal>>>=Mutex::new(None);
fn lock<T>(m:&Mutex<T>)->std::sync::MutexGuard<'_,T>{m.lock().unwrap_or_else(|e|e.into_inner())}
fn dim(d:LevelDimension)->Option<u8>{match d{LevelDimension::Overworld=>Some(0),LevelDimension::Nether=>Some(1),LevelDimension::End=>Some(2),_=>None}}
fn level_dim(h:&dyn Host,l:LevelRef)->Option<u8>{match l.dimension().id(h).as_deref(){Some("minecraft:overworld")=>Some(0),Some("minecraft:the_nether")=>Some(1),Some("minecraft:the_end")=>Some(2),_=>None}}
fn encode(entries:&HashSet<Point>)->Vec<u8>{
 let mut v=vec![1];let mut rows:Vec<_>=entries.iter().copied().collect();rows.sort_unstable();
 for (d,p) in rows{v.push(d);for n in p{v.extend(n.to_le_bytes());}}v
}
fn decode(v:&[u8])->Option<HashSet<Point>>{
 if v.first()!=Some(&1)||(v.len()-1)%13!=0||(v.len()-1)/13>MAX{return None}
 let mut out=HashSet::new();
 for b in v[1..].chunks_exact(13){
  if b[0]>2{return None}
  let p=[i32::from_le_bytes(b[1..5].try_into().ok()?),i32::from_le_bytes(b[5..9].try_into().ok()?),i32::from_le_bytes(b[9..13].try_into().ok()?)];
  if !out.insert((b[0],p)){return None}
 }Some(out)
}
fn pending(p:Point,exists:bool){
 let mut g=lock(&INDEX);let s=g.get_or_insert_with(Index::default);
 if s.pending.len()<MAX||s.pending.contains_key(&p){s.pending.insert(p,exists);}
}
pub fn changed(l:&dyn LevelHost,e:&BlockChangedEvent){
 let Some(d)=dim(e.dimension)else{return};let old=l.state_block(e.old).and_then(Joy::from_id).is_some();let new=l.state_block(e.new).and_then(Joy::from_id).is_some();
 if old!=new{pending((d,[e.pos.x,e.pos.y,e.pos.z]),new)}
}
fn sync(h:&mut dyn ServerHost){
 if lock(&INDEX).as_ref().is_none_or(|s|!s.ready){
  let entries=ConfigPath::new(FILE).ok().and_then(|p|h.world_data_files().read(&p).ok()).and_then(|v|decode(&v)).unwrap_or_default();
  let mut g=lock(&INDEX);let s=g.get_or_insert_with(Index::default);if !s.ready{for &point in &entries{s.buckets.entry(bucket(point)).or_default().insert(point.1);}s.entries=entries;s.ready=true;}
 }
 let mut g=lock(&INDEX);let s=g.get_or_insert_with(Index::default);
 let changes=std::mem::take(&mut s.pending);let mut changed=false;
 for (p,exists) in changes{
  if exists{
   if s.entries.len()<MAX&&s.entries.insert(p){s.buckets.entry(bucket(p)).or_default().insert(p.1);changed=true;}
  }else if s.entries.remove(&p){
   let k=bucket(p);if let Some(b)=s.buckets.get_mut(&k){b.remove(&p.1);if b.is_empty(){s.buckets.remove(&k);}}
   changed=true;
  }
 }
 if changed{s.dirty=true;s.revision=s.revision.wrapping_add(1);}
}
pub fn flush(h:&mut dyn ServerHost){
 sync(h);let data=lock(&INDEX).as_ref().filter(|s|s.dirty).map(|s|(s.revision,encode(&s.entries)));
 let Some((rev,bytes))=data else{return};let Ok(path)=ConfigPath::new(FILE)else{return};
 if h.world_data_files().write(&path,&bytes).is_ok(){if let Some(s)=lock(&INDEX).as_mut(){if s.revision==rev{s.dirty=false;}}}
}
pub fn reset(){*lock(&INDEX)=None;*lock(&SEATS)=None;*lock(&GOALS)=None;}
pub fn forget(id:u32){if let Some(g)=lock(&GOALS).as_mut(){g.remove(&id);}}
fn remember(id:u32,g:Goal){let mut s=lock(&GOALS);let m=s.get_or_insert_with(HashMap::new);if m.len()<256||m.contains_key(&id){m.insert(id,g);}}
fn prior(id:u32)->Option<Goal>{lock(&GOALS).as_ref().and_then(|m|m.get(&id)).copied()}
fn center(p:[i32;3])->[f64;3]{p.map(|v|v as f64+0.5)}
fn seat_position(p:[i32;3],kind:Joy)->[f64;3]{[p[0] as f64+0.5,p[1] as f64+kind.height(),p[2] as f64+0.5]}
fn actual_seat(p:[i32;3],kind:Joy,yaw:f32)->[f64;3]{
 let mut q=seat_position(p,kind);
 if kind==Joy::Gomoku{let angle=(yaw as f64).to_radians();q[0]+=1.5*angle.sin();q[2]-=1.5*angle.cos();}
 q
}
fn sq(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum()}
fn facing(yaw:f32)->&'static str{
 if !yaw.is_finite(){return "north"}
 match ((yaw.rem_euclid(360.)/90.+0.5).floor() as i32).rem_euclid(4){0=>"north",1=>"east",2=>"south",_=>"west"}
}
fn seat_yaw(kind:Joy,facing:&str)->Option<f32>{
 let opposite=match facing{"north"=>0.,"east"=>90.,"south"=>180.,"west"=>270.,_=>return None};
 let angle=(opposite+kind.yaw_offset()).rem_euclid(360.);Some(if angle>180.{angle-360.}else{angle})
}
fn block_info(h:&dyn Host,l:LevelRef,p:[i32;3])->Option<(Joy,f32)>{
 if !l.is_loaded(h,p){return None}
 let s=l.block_state(h,p)?;let kind=Joy::from_id(&s.block().id(h))?;
 if kind==Joy::Gomoku&&!super::physical_gomoku::intact(h,l,p){return None}
 if kind==Joy::Picnic&&!super::physical_picnic::intact(h,l,p){return None}
 Some((kind,seat_yaw(kind,s.property(&h.block_states(),"facing").ok().flatten()?)?))
}
fn source_matches(h:&dyn Host,s:Seat)->bool{
 let Some((kind,yaw))=block_info(h,s.level,s.pos)else{return false};
 kind==s.kind&&if kind==Joy::Picnic{picnic_seat(s.pos,s.slot).is_some_and(|(_,y)|y==s.yaw)}else{yaw==s.yaw}
}
fn valid_seat(h:&dyn Host,s:Seat)->bool{
 h.entity(s.entity.id())==Some(s.entity)&&s.entity.level(h)==Some(s.level)&&s.entity.known_uuid(h)==Some(s.uuid)&&s.entity.kind(h).is_some_and(|k|k.id(h)==KIND)
}
fn at(h:&dyn Host,l:LevelRef,p:[i32;3])->Option<Seat>{
 lock(&SEATS).as_ref()?.iter().copied().find(|s|s.level==l&&s.pos==p&&valid_seat(h,*s))
}
fn picnic_seat(p:[i32;3],slot:u8)->Option<([f64;3],f32)>{
 let [x,z,yaw]=*[[2.,2.,135.],[-1.,2.,225.],[-1.,-1.,-45.],[2.,-1.,45.]].get(slot as usize)?;
 Some(([p[0] as f64+x,p[1] as f64+0.0625,p[2] as f64+z],yaw as f32))
}
fn free_picnic(h:&dyn Host,l:LevelRef,p:[i32;3])->Vec<(u8,[f64;3],f32)>{
 let mut used=[false;4];
 if let Some(seats)=lock(&SEATS).as_ref(){
  for s in seats.iter().copied().filter(|s|s.level==l&&s.pos==p&&s.kind==Joy::Picnic&&valid_seat(h,*s)){if let Some(k)=used.get_mut(s.slot as usize){*k=true;}}
 }
 (0..4).filter(|&i|!used[i as usize]).filter_map(|i|picnic_seat(p,i).map(|(q,y)|(i,q,y))).collect()
}
fn occupied(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{
 if block_info(h,l,p).is_some_and(|(k,_)|k==Joy::Picnic){free_picnic(h,l,p).is_empty()}else{at(h,l,p).is_some()}
}
fn is_ours(h:&dyn Host,e:EntityRef)->bool{
 e.vehicle(h).is_some_and(|v|v.kind(h).is_some_and(|k|k.id(h)==KIND))
}
pub fn seated(h:&dyn ClientHost,e:EntityRef)->bool{is_ours(h,e)}
pub(crate) fn board_passenger(h:&dyn Host,l:LevelRef,p:[i32;3])->Option<EntityRef>{
 let s=at(h,l,p).filter(|s|s.kind==Joy::Gomoku&&source_matches(h,*s))?;
 let es=s.entity.passengers(h)?;if es.len()!=1{return None}
 let m=es[0];(m.vehicle(h)==Some(s.entity)&&m.kind(h).is_some_and(|k|k.id(h)==super::MAID)&&m.is_alive(h)==Some(true)).then_some(m)
}
// Return the actual native picnic vehicle identity and its centre. The
// caller validates the centre at admission/finish; tick_level also checks
// the complete mat, so a broken mat cannot retain a meal indefinitely.
pub(crate) fn picnic_source(h:&dyn Host,l:LevelRef,e:EntityRef)->Option<([i32;3],u128)>{
 let v=e.vehicle(h)?;
 let s=lock(&SEATS).as_ref()?.iter().copied().find(|s|s.kind==Joy::Picnic&&s.level==l&&s.entity==v&&valid_seat(h,*s))?;
 let es=s.entity.passengers(h)?;
 (es.len()==1&&es[0]==e&&e.level(h)==Some(l)&&e.is_alive(h)==Some(true)).then_some((s.pos,s.uuid))
}
pub fn join(h:&mut dyn ServerHost,e:EntityRef){
 if let Some(m)=h.mob(e){let _=m.set_no_ai(h,true);let _=m.stop(h);let _=m.set_can_pick_up_loot(h,false);}
 let _=e.set_invulnerable(h,true);let _=e.set_no_gravity(h,true);let _=e.set_saved(h,false);
}
pub struct Renderer;
impl EntityRenderer for Renderer{fn submit(&self,_:&EntityRenderState,_:&mut dyn BlockEntityDrawContext)->Result<(),String>{Ok(())}}
fn sit(h:&mut dyn ServerHost,l:LevelRef,p:[i32;3],passenger:EntityRef)->bool{
 if passenger.level(h)!=Some(l)||passenger.is_alive(h)!=Some(true)||passenger.vehicle(h).is_some(){return false}
 let Some((kind,mut yaw))=block_info(h,l,p)else{return false};
 if occupied(h,l,p){return false}
 if lock(&SEATS).as_ref().is_some_and(|s|s.len()>=128){return false}
 let Some(pos)=passenger.position(h)else{return false};
 if sq(pos,center(p))>36.{return false}
 let mut slot=0;
 let mut target=actual_seat(p,kind,yaw);
 if kind==Joy::Picnic{
  let Some(bb)=passenger.bounding_box(h)else{return false};
  let mut seats=free_picnic(h,l,p);
  seats.sort_by(|a,b|sq(pos,a.1).total_cmp(&sq(pos,b.1)));
  let Some((i,q,y))=seats.into_iter().find(|(_,q,_)|{
   let lo:[f64;3]=std::array::from_fn(|i|bb[0][i]-pos[i]+q[i]);
   let hi:[f64;3]=std::array::from_fn(|i|bb[1][i]-pos[i]+q[i]);
   sq(pos,*q)<4.&&l.has_collisions(h,[lo[0],lo[1],lo[2],hi[0],hi[1],hi[2]])==Some(false)
  })else{return false};
  slot=i;target=q;yaw=y;
 }
 if matches!(kind,Joy::Gomoku|Joy::Picnic){
  if !passenger.kind(h).is_some_and(|k|k.id(h)==super::MAID){return false}
  let Some(bb)=passenger.bounding_box(h)else{return false};
  let low: [f64;3]=std::array::from_fn(|i|bb[0][i]-pos[i]+target[i]);
  let high: [f64;3]=std::array::from_fn(|i|bb[1][i]-pos[i]+target[i]);
  if l.has_collisions(h,[low[0],low[1],low[2],high[0],high[1],high[2]])!=Some(false){return false}
 }
 let Some(seat)=l.spawn_mob(h,KIND,target,SpawnReason::SpawnItemUse)else{return false};
 join(h,seat);
 let ok=(||{
  let u=seat.uuid(h)?;
  if !seat.set_rotation(h,yaw,0.)||!seat.set_saved(h,false)||!seat.set_no_gravity(h,true)||block_info(h,l,p).is_none_or(|(k,y)|k!=kind||(kind!=Joy::Picnic&&y!=yaw)){return None}
  if !passenger.start_riding(h,seat,false)||passenger.vehicle(h)!=Some(seat){return None}
  let _=JOY_KIND.set(h,Holder::Entity(seat.id()),kind.wire());
  Some(Seat{level:l,pos:p,kind,yaw,slot,entity:seat,uuid:u,empty_since:None})
 })();
 if let Some(row)=ok{
  let _=passenger.set_rotation(h,yaw,0.);
  let mut g=lock(&SEATS);g.get_or_insert_with(Vec::new).push(row);
  if let Some(d)=level_dim(h,l){pending((d,p),true);}
  true
 }else{
  if passenger.vehicle(h)==Some(seat){let _=passenger.stop_riding(h);}
  let _=seat.discard(h);false
 }
}
// Higher-priority work may already own the navigation; never stop it.
pub fn interrupt(h:&mut dyn ServerHost,e:EntityRef){super::maid_animals::cancel_home_meal(h,e.id());if is_ours(h,e){clear_game_ride(h,e);let _=e.stop_riding(h);}forget(e.id());}
pub fn stop(h:&mut dyn ServerHost,e:EntityRef){
 super::maid_animals::cancel_home_meal(h,e.id());
 if is_ours(h,e){clear_game_ride(h,e);let _=e.stop_riding(h);}
 if let Some(g)=prior(e.id()){
  if g.uuid==e.known_uuid(h).unwrap_or(0)&&e.level(h)==Some(g.level)&&h.mob(e).is_some_and(|m|m.navigation_speed(h).is_some_and(|s|(s-SPEED).abs()<0.0001)){
   if let Some(m)=h.mob(e){m.stop(h);}
  }
 }
 forget(e.id());
}
pub fn tick_level(h:&mut dyn ServerHost,l:LevelRef,now:i64){
 if now%10!=0{return}
 sync(h);
 if now%100==0{flush(h);}
 let rows=lock(&SEATS).as_ref().cloned().unwrap_or_default();
 for mut s in rows.into_iter().filter(|s|s.level==l){
  let mut remove=!valid_seat(h,s);
  if !remove{
   if !source_matches(h,s){
    // Never keep a mounted carrier once its actual source block is gone.
    if let Some(pass)=s.entity.passengers(h){for p in pass{let _=p.stop_riding(h);}}
    let _=s.entity.discard(h);remove=true;
   }else if s.entity.passengers(h).is_some_and(|p|p.is_empty()){
    if s.kind==Joy::Gomoku{write_result(h,s.entity,String::new());}
    let start=*s.empty_since.get_or_insert(now);
    if now.saturating_sub(start)>10{let _=s.entity.discard(h);remove=true;}
   }else{s.empty_since=None;}
  }
  let mut g=lock(&SEATS);if let Some(rows)=g.as_mut(){
   if let Some(i)=rows.iter().position(|r|r.entity==s.entity&&r.uuid==s.uuid){
    if remove{rows.swap_remove(i);}else{rows[i]=s;}
   }
  }
 }
}
fn eligible(pos:[i32;3],at:[f64;3],home:Option<[f64;3]>)->bool{
 let radius=if home.is_some(){16.}else{8.};sq(center(pos),home.unwrap_or(at))<radius*radius&&inv::home_allows(home,center(pos))
}
fn nearby(s:&Index,d:u8,at:[f64;3],home:Option<[f64;3]>)->Vec<[i32;3]>{
 let c=home.unwrap_or(at);let q=c.map(|v|v.floor() as i32);
 let r=if home.is_some(){16}else{8};let mut out=Vec::new();
 for x in q[0].saturating_sub(r).div_euclid(16)..=q[0].saturating_add(r).div_euclid(16){
  for z in q[2].saturating_sub(r).div_euclid(16)..=q[2].saturating_add(r).div_euclid(16){
   if let Some(points)=s.buckets.get(&(d,x,z)){out.extend(points.iter().copied().filter(|p|eligible(*p,at,home)));}
  }
 }
 out
}
fn available(h:&dyn ServerHost,l:LevelRef,p:[i32;3],at0:[f64;3],home:Option<[f64;3]>)->bool{
 eligible(p,at0,home)&&block_info(h,l,p).is_some()&&!occupied(h,l,p)
}
fn in_reach(h:&dyn Host,l:LevelRef,at:[f64;3],p:[i32;3])->bool{
 if block_info(h,l,p).is_some_and(|(k,_)|k==Joy::Picnic){return free_picnic(h,l,p).iter().any(|(_,q,_)|sq(at,*q)<4.)}
 if let Some((Joy::Gomoku,yaw))=block_info(h,l,p){let target=actual_seat(p,Joy::Gomoku,yaw);return sq(at,target)<4.}
 sq(at,center(p))<4.&&super::maid_work::reachable(h,l,[at[0],at[1]+1.3,at[2]],p)
}
fn move_to(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,m:MobRef,p:[i32;3],at:[f64;3],home:Option<[f64;3]>)->bool{
 let mut pts=Vec::new();
 let radius=if block_info(h,l,p).is_some_and(|(kind,_)|matches!(kind,Joy::Gomoku|Joy::Picnic)){2}else{1};
 for dy in -1..=1{for dx in -radius..=radius{for dz in -radius..=radius{
  let q=[p[0].saturating_add(dx),p[1].saturating_add(dy),p[2].saturating_add(dz)];
  if let Some(to)=super::maid_follow::safe_destination(h,l,e,q,false){
   if inv::home_allows(home,to)&&in_reach(h,l,to,p){pts.push(to)}
  }
 }}}
 pts.sort_by(|a,b|sq(*a,at).total_cmp(&sq(*b,at)));
 pts.into_iter().take(8).any(|to|m.move_to(h,to,SPEED))
}
/// IDLE only, after owner begging and before stealing snacks. Other riding
/// systems are never seized as Joy seats.
pub fn tick(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,phase:Phase,home:Option<[f64;3]>)->bool{
 let (Some(uuid),Some(m),Some(now),Some(at0))=(e.uuid(h),h.mob(e),l.game_time(h),e.position(h))else{return false};
 if phase!=Phase::Leisure||super::owner_id(h,e.id()).is_none()||e.level(h)!=Some(l)||!matches!(e.leash_holder(h),Some(LeashHolder::Unleashed))||!inv::home_allows(home,at0){
  stop(h,e);return false
 }
 if is_ours(h,e){
  let Some(v)=e.vehicle(h)else{return false};
  let row=lock(&SEATS).as_ref().and_then(|rows|rows.iter().copied().find(|s|s.entity==v&&valid_seat(h,*s)));
  if let Some(s)=row.filter(|s|source_matches(h,*s)&&inv::home_allows(home,center(s.pos))){
   forget(e.id());m.stop(h);let _=e.set_rotation(h,s.yaw,0.);
   if now%20==0&&s.kind!=Joy::Gomoku{let _=inv::favor_apply(h,e,s.kind.favor_key(),if s.kind==Joy::Picnic{1}else{2},24000);}
   return true
  }
  stop(h,e);return false
 }
 if e.vehicle(h).is_some(){forget(e.id());return false}
 let old=prior(e.id()).filter(|g|g.uuid==uuid&&g.level==l&&now>=g.last&&now-g.last<=10);
 let ours=old.is_some()&&m.navigation_speed(h).is_some_and(|s|(s-SPEED).abs()<0.0001);
 if !ours&&m.is_done(h)!=Some(true){forget(e.id());return false}
 if let Some(g)=old.filter(|g|now<=g.until&&available(h,l,g.pos,at0,home)){
  if in_reach(h,l,at0,g.pos){m.stop(h);forget(e.id());return sit(h,l,g.pos,e)}
  if ours&&m.is_done(h)==Some(false){remember(e.id(),Goal{last:now,..g});return true}
 }
 if ours{m.stop(h);}forget(e.id());
 let Some(d)=level_dim(h,l)else{return false};
 let points=lock(&INDEX).as_ref().map(|s|nearby(s,d,at0,home)).unwrap_or_default();
 let mut points=points;points.sort_by(|a,b|sq(center(*a),at0).total_cmp(&sq(center(*b),at0)));
 for p in points.into_iter().take(16){
  if !l.is_loaded(h,p){continue}
  if block_info(h,l,p).is_none(){pending((d,p),false);continue}
  if !available(h,l,p,at0,home){continue}
  if in_reach(h,l,at0,p){m.stop(h);if sit(h,l,p,e){return true}}
  else if move_to(h,l,e,m,p,at0,home){remember(e.id(),Goal{uuid,level:l,pos:p,last:now,until:now.saturating_add(TIMEOUT)});return true}
 }
 false
}
pub struct JoyBlock;
#[mod_api::horizon_part]
impl BlockPart for JoyBlock{
 fn state_for_placement(&self,l:&dyn LevelHost,e:&mut StateForPlacementEvent<'_>)->Option<Option<BlockState>>{
  Some(l.state_with_property(e.state,"facing",facing(e.context.yaw)))
 }
 fn use_without_item(&self,h:&mut dyn ServerHost,e:&mut UseWithoutItemEvent<'_>)->Option<InteractionResult>{
  let p=h.player(e.click.player)?;
  if p.is_spectator(h)!=Some(false)||p.is_fake(h)!=Some(false){return None}
  let l=p.level(h)?;
  if sit(h,l,e.click.pos,p.entity()){Some(InteractionResult::SuccessServer)}else{None}
 }
}
#[test]fn source_geometry_seat_and_facing(){
 let p=[4,64,-6];
 assert_eq!(seat_position(p,Joy::Bookshelf),[4.5,64.375,-5.5]);
 assert_eq!(seat_position(p,Joy::Computer),[4.5,65.,-5.5]);
 assert_eq!(seat_position(p,Joy::Keyboard),[4.5,64.625,-5.5]);
 assert_eq!([0.,90.,180.,270.].map(facing),["north","east","south","west"]);
 let f=["north","east","south","west"];
 assert_eq!(f.map(|v|seat_yaw(Joy::Bookshelf,v)),[Some(-90.),Some(0.),Some(90.),Some(180.)]);
 assert_eq!(f.map(|v|seat_yaw(Joy::Computer,v)),[Some(180.),Some(-90.),Some(0.),Some(90.)]);
 assert_eq!(f.map(|v|seat_yaw(Joy::Keyboard,v)),[Some(0.),Some(90.),Some(180.),Some(-90.)]);
}
#[test]fn index_dimension_scope_and_bounds(){
 let points=[(0,[0,64,0]),(1,[0,64,0]),(2,[-30,90,50])].into_iter().collect();assert_eq!(decode(&encode(&points)),Some(points));
 assert!(decode(&[]).is_none());assert!(decode(&[1,2]).is_none());
 let mut b=encode(&[(0,[0,0,0])].into_iter().collect());b[1]=3;assert!(decode(&b).is_none());
 assert!(eligible([3,0,0],[0.5;3],None));assert!(!eligible([9,0,0],[0.5;3],None));
}

#[test]fn spatial_index_checks_only_matching_nearby_buckets(){
 let points=[(0,[-1,0,-1]),(1,[-1,0,-1]),(0,[17,0,0]),(0,[0,1,0])];
 let mut state=Index::default();for p in points{state.buckets.entry(bucket(p)).or_default().insert(p.1);}
 let mut near=nearby(&state,0,[0.5;3],None);near.sort_unstable();assert_eq!(near,vec![[-1,0,-1],[0,1,0]]);
}

#[test]fn original_joy_types_have_independent_favor_keys_and_no_fake_items(){
 assert_eq!(IDS.map(Joy::from_id),[Some(Joy::Bookshelf),Some(Joy::Computer),Some(Joy::Keyboard)]);
 assert_eq!([Joy::Bookshelf,Joy::Computer,Joy::Keyboard].map(Joy::favor_key),["bookshelf","computer","keyboard"]);
 assert_eq!(Joy::from_id("minecraft:paper"),None);
 assert_eq!(seat_yaw(Joy::Keyboard,"up"),None);
 // Old v1 files store positions, not types; the block type is validated
 // against actual loaded block state, so bookmarks survive the upgrade.
 let old=vec![1,0,0,0,0,0,64,0,0,0,0,0,0,0];
 assert_eq!(decode(&old),Some([(0,[0,64,0])].into_iter().collect()));
}

#[test]fn original_joy_wire_has_no_other_vehicle_alias(){
 for k in [Joy::Bookshelf,Joy::Computer,Joy::Keyboard]{assert_eq!(Joy::from_wire(k.wire()),Some(k));}
 assert_eq!(Joy::from_wire(0),None);assert_eq!(Joy::from_wire(4),Some(Joy::Gomoku));assert_eq!(Joy::from_wire(-1),None);
 let codec=JOY_KIND.codec.as_ref().unwrap();
 for v in 0..5{assert_eq!((codec.decode)(&(codec.encode)(&v).unwrap()).unwrap(),v);}
 assert_eq!((codec.decode)(&[("kind".into(),Tag::Int(5))].into()).unwrap(),5);
 assert!((codec.decode)(&[("kind".into(),Tag::Int(6))].into()).is_err());
}

#[test]fn original_picnic_four_independent_seats(){
 let c=[3,64,-8];
 let q:[([f64;3],f32);4]=std::array::from_fn(|i|picnic_seat(c,i as u8).unwrap());
 assert_eq!(q.map(|(p,_)|p),[[5.,64.0625,-6.],[2.,64.0625,-6.],[2.,64.0625,-9.],[5.,64.0625,-9.]]);
 assert_eq!(q.map(|(_,y)|y),[135.,225.,-45.,45.]);assert!(picnic_seat(c,4).is_none());
 assert_eq!(Joy::from_wire(5),Some(Joy::Picnic));
}
#[cfg(test)]
#[test]fn gomoku_result_is_bound_to_current_maid_and_seat(){
 let win=format!("{:032x}:{:032x}:1",123,456);
 let loss=format!("{:032x}:{:032x}:2",123,456);
 assert_eq!(result_for(&win,Some(123),Some(456)),1);
 assert_eq!(result_for(&loss,Some(123),Some(456)),2);
 assert_eq!(result_for(&win,Some(124),Some(456)),0);
 assert_eq!(result_for(&win,Some(123),Some(457)),0);
 assert_eq!(result_for(&win,None,Some(456)),0);
 assert_eq!(result_for("",Some(123),Some(456)),0);
 assert!(parse_result("123:456:1").is_none());
 assert!(parse_result(&format!("{:032x}:{:032x}:3",123,456)).is_none());
 assert!(parse_result(&format!("{:032x}:{:032x}:1",0,456)).is_none());
}
