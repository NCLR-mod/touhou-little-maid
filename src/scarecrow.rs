//! Native two-block scarecrow with a persistent, bounded world index. The
//! original uses a POI square query; NCLR's public API has no POI search.
//! Tracking committed block changes avoids scanning cubic terrain or loading it.
use mod_api::*;
use std::{collections::{HashMap,HashSet},sync::Mutex};
pub const ID:&str="touhou_little_maid:scarecrow";
const FILE:&str="scarecrows-v1.dat";const RANGE:i64=48;const MAX:usize=16384;
#[derive(Default)]struct State{ready:bool,dirty:bool,revision:u64,entries:HashSet<[i32;3]>,pending:HashMap<[i32;3],bool>}
static STATE:Mutex<Option<State>>=Mutex::new(None);
fn encode(points:&HashSet<[i32;3]>)->Vec<u8>{let mut v=vec![1];let mut points:Vec<_>=points.iter().copied().collect();points.sort_unstable();for p in points{for n in p{v.extend(n.to_le_bytes());}}v}
fn decode(v:&[u8])->Option<HashSet<[i32;3]>>{if v.first()!=Some(&1)||(v.len()-1)%12!=0||(v.len()-1)/12>MAX{return None}let mut m=HashSet::new();for b in v[1..].chunks_exact(12){m.insert([i32::from_le_bytes(b[0..4].try_into().ok()?),i32::from_le_bytes(b[4..8].try_into().ok()?),i32::from_le_bytes(b[8..12].try_into().ok()?)]);}Some(m)}
fn inside(a:[i32;3],b:[i32;3])->bool{(i64::from(a[0])-i64::from(b[0])).abs()<=RANGE&&(i64::from(a[2])-i64::from(b[2])).abs()<=RANGE}
pub fn reset(){*STATE.lock().unwrap_or_else(|e|e.into_inner())=None;}
pub fn changed(level:&dyn LevelHost,e:&BlockChangedEvent){
 if e.dimension!=LevelDimension::Overworld{return}
 let is_lower=|s|level.state_block(s)==Some(ID)&&level.state_property(s,"half")==Some("lower");
 let old=is_lower(e.old);let new=is_lower(e.new);if old==new{return}
 let p=[e.pos.x,e.pos.y,e.pos.z];let mut g=STATE.lock().unwrap_or_else(|e|e.into_inner());let state=g.get_or_insert_with(State::default);
 if state.pending.len()<MAX||state.pending.contains_key(&p){state.pending.insert(p,new);}
}
fn sync(h:&mut dyn ServerHost){
 let load=STATE.lock().unwrap_or_else(|e|e.into_inner()).as_ref().is_none_or(|s|!s.ready);
 if load{
  let points=ConfigPath::new(FILE).ok().and_then(|p|h.world_data_files().read(&p).ok()).and_then(|v|decode(&v)).unwrap_or_default();
  let mut g=STATE.lock().unwrap_or_else(|e|e.into_inner());let s=g.get_or_insert_with(State::default);if !s.ready{s.entries=points;s.ready=true;}
 }
 let mut g=STATE.lock().unwrap_or_else(|e|e.into_inner());let s=g.get_or_insert_with(State::default);let pending=std::mem::take(&mut s.pending);
 let mut changed=false;for (pos,exists) in pending{if exists{if s.entries.len()<MAX{changed|=s.entries.insert(pos);}}else{changed|=s.entries.remove(&pos);}}
 if changed{s.dirty=true;s.revision=s.revision.wrapping_add(1);}
}
pub fn flush(h:&mut dyn ServerHost){
 sync(h);let data=STATE.lock().unwrap_or_else(|e|e.into_inner()).as_ref().filter(|s|s.dirty).map(|s|(s.revision,encode(&s.entries)));let Some((rev,bytes))=data else{return};let Ok(path)=ConfigPath::new(FILE)else{return};
 if h.world_data_files().write(&path,&bytes).is_ok(){if let Some(s)=STATE.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){if s.revision==rev{s.dirty=false;}}}
}
pub fn tick(h:&mut dyn ServerHost,l:LevelRef){if l.dimension().id(h).as_deref()!=Some("minecraft:overworld"){return}sync(h);if l.game_time(h).is_some_and(|t|t%100==0){flush(h);}}
pub fn protects(h:&mut dyn ServerHost,l:LevelRef,p:[i32;3])->bool{
 if l.dimension().id(h).as_deref()!=Some("minecraft:overworld"){return false}
 let points=STATE.lock().unwrap_or_else(|e|e.into_inner()).as_ref().map(|s|s.entries.iter().copied().filter(|v|inside(*v,p)).collect::<Vec<_>>()).unwrap_or_default();
 for pos in points{
  if !l.is_loaded(h,pos)||l.block(h,pos).is_some_and(|b|b.id(h)==ID){return true}
  let mut g=STATE.lock().unwrap_or_else(|e|e.into_inner());if let Some(s)=g.as_mut(){if s.entries.remove(&pos){s.dirty=true;s.revision=s.revision.wrapping_add(1);}}
 }
 false
}
pub struct Scarecrow;
#[mod_api::horizon_part]
impl BlockPart for Scarecrow{
 fn state_for_placement(&self,l:&dyn LevelHost,e:&mut StateForPlacementEvent<'_>)->Option<Option<BlockState>>{
  let p=e.context.pos;let above=[p.x,p.y.saturating_add(1),p.z];
  // Do not silently replace the upper half of someone's structure.
  let free=l.block_state(above).and_then(|s|l.state_block(s)).is_some_and(|s|matches!(s,"minecraft:air"|"minecraft:cave_air"|"minecraft:void_air"));if !free{return Some(None)}
  let yaw=(e.context.yaw/90.).round() as i32;let face=match yaw.rem_euclid(4){0=>"south",1=>"west",2=>"north",_=>"east"};
  Some(l.state_with_property(e.state,"half","lower").and_then(|s|l.state_with_property(s,"facing",face)))
 }
 fn can_survive(&self,l:&dyn LevelHost,e:&mut CanSurviveEvent)->Option<bool>{
  let p=e.pos;let below=[p.x,p.y.saturating_sub(1),p.z];
  if l.state_property(e.state,"half")==Some("upper"){Some(l.block_state(below).is_some_and(|s|l.state_block(s)==Some(ID)&&l.state_property(s,"half")==Some("lower")))}else{l.face_sturdy(below,BlockFace::Up,SupportType::Full)}
 }
}
#[test]fn index_and_original_square(){let points=[[0,64,0],[-31,84,999]].into_iter().collect();assert_eq!(decode(&encode(&points)),Some(points));assert!(decode(&[1,2]).is_none());assert!(inside([0,64,0],[48,100,48]));assert!(!inside([0,64,0],[49,64,0]));}
