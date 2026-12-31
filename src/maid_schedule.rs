//! Original day/night/all-day schedule, mapped to native NCLR navigation and
//! real bed sleep. Existing unscheduled saves remain all-day until selected.
use mod_api::*;
use std::{collections::HashMap,sync::Mutex};
use super::{maid_inventory as inv,maid_items,owner_id};
pub static SHIFT:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"work_shift",default:||2,codec:Some(AttachmentCodec{encode:|v|Ok([("shift".into(),Tag::Int(*v))].into()),decode:|d|match d.get(&"shift".into()){Some(Tag::Int(n))=>Ok((*n).clamp(0,2)),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:false};
#[derive(Clone,Copy,Debug,Eq,PartialEq)]pub enum Phase{Work,Rest,Leisure}
pub fn phase(shift:i32,time:i64)->Phase{let t=time.rem_euclid(24000);match shift{0=>if t<12000{Phase::Work}else if t<16000{Phase::Leisure}else{Phase::Rest},1=>if t<8000{Phase::Rest}else if t<12000{Phase::Leisure}else{Phase::Work},_=>Phase::Work}}
pub fn chosen(h:&mut dyn ServerHost,id:u32)->i32{SHIFT.get_existing(h,Holder::Entity(id)).ok().flatten().unwrap_or_else(||if maid_items::SCHEDULE.get_existing(h,Holder::Entity(id)).ok().flatten().is_some_and(|d|!d.is_empty()){0}else{2}).clamp(0,2)}
pub fn name(shift:i32)->&'static str{match shift{0=>"白班",1=>"夜班",_=>"全天"}}
pub fn current(h:&mut dyn ServerHost,l:LevelRef,id:u32)->Phase{let n=chosen(h,id);phase(n,l.day_time(h).unwrap_or(0))}
pub fn cycle(h:&mut dyn ServerHost,e:EntityRef,back:bool)->i32{let old=chosen(h,e.id());let n=(old+if back{2}else{1})%3;if SHIFT.set(h,Holder::Entity(e.id()),n).is_ok(){wake(h,e);n}else{old}}
static BED:Mutex<Option<HashMap<u32,[i32;3]>>>=Mutex::new(None);
static LEISURE:Mutex<Option<HashMap<u32,[f64;3]>>>=Mutex::new(None);
static SLEEP_DIR:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"sleep_display_direction",default:||-1,codec:Some(AttachmentCodec{encode:|v|Ok([("dir".into(),Tag::Int(*v))].into()),decode:|d|match d.get(&"dir".into()){Some(Tag::Int(n))=>Ok((*n).clamp(-1,3)),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:true};
static CLIENT_SLEEP:Mutex<Option<HashMap<u32,i32>>>=Mutex::new(None);
fn facing(h:&dyn Host,l:LevelRef,p:[i32;3])->i32{let Some(s)=l.block_state(h,p)else{return -1};let meta=h.block_states();match s.property(&meta,"facing").ok().flatten(){Some("north")=>0,Some("south")=>1,Some("west")=>2,Some("east")=>3,_=>-1}}
fn sleep_dir(h:&mut dyn ServerHost,id:u32,dir:i32){let holder=Holder::Entity(id);if SLEEP_DIR.get_existing(h,holder).ok().flatten().unwrap_or(-1)!=dir{let _=SLEEP_DIR.set(h,holder,dir);}}
pub fn client_tick(h:&mut dyn ClientHost,seen:&std::collections::HashSet<u32>){let mut m=HashMap::new();for &id in seen.iter().take(128){if let Some(d)=SLEEP_DIR.get_existing(h,Holder::Entity(id)).ok().flatten().filter(|d|(0..=3).contains(d)){m.insert(id,d);}}*CLIENT_SLEEP.lock().unwrap_or_else(|e|e.into_inner())=Some(m);}
pub fn sleep_transform(e:&EntityRenderState,d:&mut dyn BlockEntityDrawContext)->bool{
 let Some(l)=e.living else{return false};if l.pose!=Pose::Sleeping{return false}
 let dir=l.bed_orientation.map(|d|match d{Direction::North=>0,Direction::South=>1,Direction::West=>2,Direction::East=>3,_=>-1}).filter(|n|*n>=0).or_else(||CLIENT_SLEEP.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&e.id)).copied()).unwrap_or(-1);
 let (x,z,yaw)=match dir{0=>(0.,-1.,180.),1=>(0.,1.,0.),2=>(-1.,0.,-90.),3=>(1.,0.,90.),_=>return false};
 d.translate([-x*1.35,0.13,-z*1.35]);d.rotate_about([0.,1.,0.],yaw,[0.;3]);d.rotate_about([1.,0.,0.],90.,[0.;3]);d.rotate_about([0.,1.,0.],l.body_rot,[0.;3]);true
}
pub fn wake(h:&mut dyn ServerHost,e:EntityRef){if let Some(l)=h.living(e){if l.is_sleeping(h)==Some(true){let _=l.stop_sleeping(h);}}sleep_dir(h,e.id(),-1);}
pub fn forget(id:u32){if let Some(m)=BED.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){m.remove(&id);}if let Some(m)=LEISURE.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){m.remove(&id);}}
fn valid_bed(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{
 let Some(s)=l.block_state(h,p)else{return false};let id=s.block().id(h);if !id.ends_with("_bed"){return false}if id==super::maid_bed::ID&&!super::maid_bed::intact(h,l,p){return false}
 let meta=h.block_states();s.property(&meta,"part").ok().flatten()==Some("head")&&s.property(&meta,"occupied").ok().flatten()!=Some("true")
}
fn sq(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum()}
fn center(p:[i32;3])->[f64;3]{[p[0] as f64+0.5,p[1] as f64+0.5,p[2] as f64+0.5]}
fn find_bed(h:&dyn Host,l:LevelRef,at:[i32;3],r:i32)->Option<[i32;3]>{
 let mut best=None;let mut bd=f64::MAX;let mut original=None;let mut od=f64::MAX;
 for dy in -1..=1{for x in -r..=r{for z in -r..=r{let p=[at[0]+x,at[1]+dy,at[2]+z];let d=sq(center(at),center(p));if (d<bd||d<od)&&valid_bed(h,l,p){if l.block(h,p).is_some_and(|b|b.id(h)==super::maid_bed::ID){if d<od{original=Some(p);od=d;}}else if d<bd{best=Some(p);bd=d;}}}}}original.or(best)
}
fn anchor(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,n:i32)->Option<[i32;3]>{
 let d=maid_items::SCHEDULE.get_existing(h,Holder::Entity(e.id())).ok().flatten()?;
 if l.dimension().id(h)!=maid_items::str_tag(&d,"dimension"){return None}
 let point=|n|Some([maid_items::int_tag(&d,&format!("p{n}_0"))?,maid_items::int_tag(&d,&format!("p{n}_1"))?,maid_items::int_tag(&d,&format!("p{n}_2"))?]);
 point(n).or_else(||point(0))
}
pub fn work_center(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef)->Option<[f64;3]>{anchor(h,l,e,0).map(center)}
pub fn leisure_center(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef)->Option<[f64;3]>{anchor(h,l,e,2).map(center)}
fn leisure(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,m:MobRef,at:[f64;3],around:[f64;3],now:i64){
 if sq(at,around)>36.{m.move_to(h,around,0.45);return}
 let existing=LEISURE.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|v|v.get(&e.id())).copied();
 if let Some(p)=existing.filter(|p|sq(*p,around)<25.&&sq(*p,at)>1.5){m.move_to(h,p,0.35);return}
 if (now/10+e.id() as i64).rem_euclid(12)!=0{m.stop(h);return}
 let q=around.map(|n|n.floor() as i32);let seed=(now as u64).wrapping_add(e.id() as u64*17);
 for k in 0..12u64{let r=seed.wrapping_add(k*7919).wrapping_mul(1103515245);let p=[q[0]+((r>>12)%7) as i32-3,q[1],q[2]+((r>>21)%7) as i32-3];
  if l.is_loaded(h,p)&&l.block_face_sturdy(h,[p[0],p[1]-1,p[2]],BlockFace::Up,SupportType::Full)==Some(true)&&(0..2).all(|dy|l.block(h,[p[0],p[1]+dy,p[2]]).is_some_and(|b|b.id(h)=="minecraft:air")){
   let p=[p[0]as f64+0.5,p[1]as f64,p[2]as f64+0.5];let mut g=LEISURE.lock().unwrap_or_else(|e|e.into_inner());let map=g.get_or_insert_with(HashMap::new);if map.len()>=256{map.clear()}map.insert(e.id(),p);drop(g);m.move_to(h,p,0.35);return
  }
 }m.stop(h);
}
pub fn tick(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef)->bool{
 let now=l.game_time(h).unwrap_or(0);let ph=current(h,l,e.id());let Some(m)=h.mob(e)else{return false};let Some(at)=e.position(h)else{return false};
 if ph!=Phase::Rest{wake(h,e);if let Some(map)=BED.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){map.remove(&e.id());}}
 if ph!=Phase::Leisure{if let Some(map)=LEISURE.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){map.remove(&e.id());}}
 if ph==Phase::Work{
  if let Some(p)=anchor(h,l,e,0){let to=center(p);if sq(at,to)>256.{m.move_to(h,to,0.5);return true}}
  return false
 }
 // Rest/leisure never consume work materials or acquire attack targets. An
 // owned bed or compass anchor stays bounded to the currently loaded level.
 let _=m.set_target(h,None);
 if ph==Phase::Rest{
  if h.living(e).is_some_and(|v|v.is_sleeping(h)==Some(true)){
   m.stop(h);if let Some(pos)=h.living(e).and_then(|v|v.sleeping_pos(h)){let d=facing(h,l,pos);sleep_dir(h,e.id(),d);}if now%200==0{inv::favor_apply(h,e,"sleep",2,24000);}return true
  }
  if e.vehicle(h).is_some(){return true}
  let explicit=anchor(h,l,e,1);let search=explicit.or_else(||inv::home(h,e).map(|p|p.map(|v|v.floor() as i32))).or_else(||e.block_position(h));
  let cached=BED.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&e.id())).copied();
  let mut bed=cached.filter(|p|sq(at,center(*p))<4096.&&valid_bed(h,l,*p));
  if bed.is_none(){forget(e.id());if (now/10+e.id() as i64).rem_euclid(4)==0{if let Some(p)=search{bed=find_bed(h,l,p,if explicit.is_some(){2}else{4});if let Some(b)=bed{let mut g=BED.lock().unwrap_or_else(|e|e.into_inner());let map=g.get_or_insert_with(HashMap::new);if map.len()>=256{map.clear()}map.insert(e.id(),b);}}}}
  if let Some(pos)=bed{let target=center(pos);if sq(at,target)>3.0{m.move_to(h,target,0.45);}else{m.stop(h);if let Some(v)=h.living(e){if v.start_sleeping(h,pos){let d=facing(h,l,pos);sleep_dir(h,e.id(),d);inv::favor_apply(h,e,"sleep",2,24000);}else{forget(e.id());}}}return true}
 }
 if let Some(p)=anchor(h,l,e,if ph==Phase::Rest{1}else{2}){let target=center(p);if ph==Phase::Leisure{leisure(h,l,e,m,at,target,now);}else if sq(at,target)>4.{m.move_to(h,target,0.45);}else{m.stop(h);}return true}
 if let Some(home)=inv::home(h,e){if ph==Phase::Leisure{leisure(h,l,e,m,at,home,now);}else if !inv::home_allows(Some(home),at){m.move_to(h,home,0.45);}else{m.stop(h);}return true}
 if let Some(p)=owner_id(h,e.id()).and_then(|id|h.player(id)).filter(|p|p.level(h)==Some(l)).and_then(|p|p.entity().position(h)){if ph==Phase::Leisure{leisure(h,l,e,m,at,p,now);}else if sq(at,p)>64.{m.move_to(h,p,0.5);}else{m.stop(h);}}else{m.stop(h);}
 true
}
#[test]fn original_shifts(){use Phase::*;assert_eq!([0,11999,12000,15999,16000,23999,24000].map(|t|phase(0,t)),[Work,Work,Leisure,Leisure,Rest,Rest,Work]);assert_eq!([0,7999,8000,11999,12000,23999].map(|t|phase(1,t)),[Rest,Rest,Leisure,Leisure,Work,Work]);assert_eq!(phase(2,18000),Work);}
