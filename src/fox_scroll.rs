 //! Original two fox scrolls. World-scoped durable last-seen index, no chunk loading.
 //! Owner-only original selection UI, with a compatible paged chat fallback.
use mod_api::*;
use std::{collections::{BTreeMap,HashMap},sync::Mutex};
const FILE:&str="fox-scroll-index-v1.dat";
const MAX:usize=4096;
const MAX_BYTES:u64=8+MAX as u64*(1+16+16+12+8+2+128+2+256);
const PAGE:usize=10;
const MAGIC:&[u8;4]=b"FSX1";
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Hash)]
pub(crate) enum Kind{Maid,Grave}
impl Kind{
 pub(crate) fn from_item(id:&str)->Option<Self>{match id{"touhou_little_maid:red_fox_scroll"=>Some(Self::Maid),"touhou_little_maid:white_fox_scroll"=>Some(Self::Grave),_=>None}}
 pub(crate) fn byte(self)->u8{match self{Self::Maid=>0,Self::Grave=>1}}
 pub(crate) fn from_byte(v:u8)->Option<Self>{match v{0=>Some(Self::Maid),1=>Some(Self::Grave),_=>None}}
}
pub(crate) type Key=(Kind,u128);
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct Record{pub owner:u128,pub dim:String,pub pos:[i32;3],pub name:String,pub seen:i64}
#[derive(Default)]struct Index{entries:BTreeMap<Key,Record>,dirty:bool,revision:u64,pages:HashMap<(u128,Kind),usize>}
static INDEX:Mutex<Option<Index>>=Mutex::new(None);
static UNAVAILABLE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
fn lock()->std::sync::MutexGuard<'static,Option<Index>>{INDEX.lock().unwrap_or_else(|e|e.into_inner())}
fn clean_name(s:&str)->String{s.chars().filter(|c|!c.is_control()&&*c!='\u{00a7}').take(64).collect()}
fn valid(r:&Record)->bool{r.owner!=0&&!r.dim.is_empty()&&r.dim.len()<=128&&Identifier::parse_namespaced(&r.dim).is_some()&&r.name.len()<=256&&!r.name.chars().any(char::is_control)&&r.seen>=0}
fn encode(m:&BTreeMap<Key,Record>)->Vec<u8>{
 let mut v=Vec::new();v.extend(MAGIC);v.extend((m.len() as u32).to_le_bytes());
 for ((k,id),r) in m{v.push(k.byte());v.extend(id.to_le_bytes());v.extend(r.owner.to_le_bytes());for x in r.pos{v.extend(x.to_le_bytes());}v.extend(r.seen.to_le_bytes());for s in [&r.dim,&r.name]{v.extend((s.len() as u16).to_le_bytes());v.extend(s.as_bytes());}}
 v
}
fn take<const N:usize>(v:&mut &[u8])->Option<[u8;N]>{let (a,b)=v.split_at_checked(N)?;*v=b;a.try_into().ok()}
fn string(v:&mut &[u8],max:usize)->Option<String>{let n=u16::from_le_bytes(take(v)?) as usize;if n>max{return None}let (a,b)=v.split_at_checked(n)?;*v=b;String::from_utf8(a.to_vec()).ok()}
fn decode(mut v:&[u8])->Option<BTreeMap<Key,Record>>{
 if &take::<4>(&mut v)?!=MAGIC{return None}
 let n=u32::from_le_bytes(take(&mut v)?) as usize;if n>MAX{return None}
 let mut out=BTreeMap::new();
 for _ in 0..n{
  let k=Kind::from_byte(take::<1>(&mut v)?[0])?;let id=u128::from_le_bytes(take(&mut v)?);
  let owner=u128::from_le_bytes(take(&mut v)?);
  let pos=[i32::from_le_bytes(take(&mut v)?),i32::from_le_bytes(take(&mut v)?),i32::from_le_bytes(take(&mut v)?)];
  let seen=i64::from_le_bytes(take(&mut v)?);
  let dim=string(&mut v,128)?;let name=string(&mut v,256)?;let r=Record{owner,dim,pos,seen,name};
  if id==0||!valid(&r)||out.insert((k,id),r).is_some(){return None}
 }
 if !v.is_empty(){return None}Some(out)
}
fn ensure(h:&dyn ServerHost)->bool{
 if lock().is_some(){return true}
 if UNAVAILABLE.load(std::sync::atomic::Ordering::Relaxed){return false}
 let Ok(path)=ConfigPath::new(FILE)else{return false};
 let entries=match h.world_data_files().stat(&path){
  Ok(Some(st)) if st.kind==ConfigEntryKind::File&&st.len<=MAX_BYTES=>match h.world_data_files().read(&path){Ok(v)=>match decode(&v){Some(m)=>m,None=>{UNAVAILABLE.store(true,std::sync::atomic::Ordering::Relaxed);return false}},Err(ConfigFileError::NotFound)=>BTreeMap::new(),Err(ConfigFileError::NoWorld)=>return false,Err(_)=>{UNAVAILABLE.store(true,std::sync::atomic::Ordering::Relaxed);return false}},
  Ok(None)|Err(ConfigFileError::NotFound)=>BTreeMap::new(),Err(ConfigFileError::NoWorld)=>return false,
  _=>{UNAVAILABLE.store(true,std::sync::atomic::Ordering::Relaxed);return false}
 };
 let mut g=lock();if g.is_none(){*g=Some(Index{entries,..Default::default()});}true
}
fn put(s:&mut Index,k:Key,r:Record){
 if k.1==0||!valid(&r){return}
 if let Some(old)=s.entries.get(&k){
   if old.owner==r.owner&&old.dim==r.dim&&old.pos==r.pos&&old.name==r.name{return}
 }else if s.entries.len()>=MAX{return}
 s.entries.insert(k,r);s.dirty=true;s.revision=s.revision.wrapping_add(1);
}
fn remove(s:&mut Index,k:Key){if s.entries.remove(&k).is_some(){s.dirty=true;s.revision=s.revision.wrapping_add(1);}}
pub(crate) fn reset(){super::fox_scroll_ui::reset_server();*lock()=None;UNAVAILABLE.store(false,std::sync::atomic::Ordering::Relaxed);}
pub(crate) fn flush(h:&dyn ServerHost){
 let (bytes,rev)={let g=lock();let Some(s)=g.as_ref().filter(|s|s.dirty)else{return};(encode(&s.entries),s.revision)};
 let Ok(path)=ConfigPath::new(FILE)else{return};
 if h.world_data_files().write(&path,&bytes).is_ok(){if let Some(s)=lock().as_mut(){if s.revision==rev{s.dirty=false;}}}
}
// Maids preserve a stable portable identity across a photo/slab respawn.
// Ordinary maids already use the native UUID as that identity. Keep the
// FSX1 schema and migrate the old native-keyed row when the maid is observed.
pub(crate) fn stable_id(s:&str)->Option<u128>{if s.len()!=32||!s.bytes().all(|c|c.is_ascii_hexdigit()){return None}u128::from_str_radix(s,16).ok().filter(|n|*n!=0)}
pub(crate) fn maid_key(h:&mut dyn ServerHost,e:EntityRef)->Option<u128>{
 super::maid_items::identity(h,e).as_deref().and_then(stable_id).or_else(||e.uuid(h))
}
fn put_maid(s:&mut Index,native:u128,stable:u128,r:Record){
 if stable==0||native==0||!valid(&r){return}
 // Remove an old row only for the actual native UUID being observed.
 if stable!=native{remove(s,(Kind::Maid,native));}
 put(s,(Kind::Maid,stable),r);
}
pub(crate) fn forget_maid(h:&dyn ServerHost,native:Option<u128>,stable:Option<u128>){
 if !ensure(h){return}
 if let Some(s)=lock().as_mut(){
  if let Some(id)=native{remove(s,(Kind::Maid,id));}
  if let Some(id)=stable{remove(s,(Kind::Maid,id));}
 }
}
pub(crate) fn forget(h:&dyn ServerHost,kind:Kind,uuid:Option<u128>){
 let Some(id)=uuid else{return};if !ensure(h){return}if let Some(s)=lock().as_mut(){remove(s,(kind,id));}
}
pub(crate) fn observe(h:&mut dyn ServerHost,e:EntityRef,kind:Kind,name:Option<&str>){
 let Some(id)=e.uuid(h)else{return};
 let Some(owner)=super::owner_id(h,e.id())else{return};
 if e.is_alive(h)!=Some(true)||!ensure(h){return}
 let Some(l)=e.level(h)else{return};let Some(dim)=l.dimension().id(h)else{return};
 let Some(pos)=e.block_position(h)else{return};let Some(seen)=l.game_time(h).filter(|n|*n>=0)else{return};
 let name=match name{Some(n)=>clean_name(n),None=>{
  // Preserve the recorded maid name when an existing grave reloads.
  let g=lock();let old=g.as_ref().and_then(|s|s.entries.get(&(kind,id))).filter(|r|r.owner==owner).map(|r|r.name.clone());drop(g);
  if kind==Kind::Grave{old.unwrap_or_else(||clean_name(&e.name(h).unwrap_or_else(||"Tombstone".into())))}else{clean_name(&e.name(h).unwrap_or_else(||"Maid".into()))}
 }};
 let r=Record{owner,dim,pos,name,seen};
 let stable=if kind==Kind::Maid{maid_key(h,e).unwrap_or(id)}else{id};
 if let Some(s)=lock().as_mut(){if kind==Kind::Maid{put_maid(s,id,stable,r)}else{put(s,(kind,id),r);}}
}
pub(crate) fn tick(h:&mut dyn ServerHost,l:LevelRef,entities:&[EntityRef],now:i64){
 // Observe at most once per five seconds per maid, spread across ticks.
 if now%10!=0{return}
 let bucket=now.div_euclid(10).rem_euclid(10) as u32;
 for e in entities.iter().copied().filter(|e|e.id()%10==bucket){if e.level(h)==Some(l){observe(h,e,Kind::Maid,None);}}
 if now%200==0&&l.dimension().id(h).as_deref()==Some("minecraft:overworld"){flush(h);}
}
fn list(s:&Index,owner:u128,kind:Kind)->Vec<Record>{
 let mut rows:Vec<_>=s.entries.iter().filter(|((k,_),r)|*k==kind&&r.owner==owner).map(|(_,r)|r.clone()).collect();
 rows.sort_by(|a,b|a.dim.cmp(&b.dim).then_with(||b.seen.cmp(&a.seen)).then_with(||a.name.cmp(&b.name)).then_with(||a.pos.cmp(&b.pos)));rows
}
pub(crate) fn owned(h:&dyn ServerHost,owner:u128,kind:Kind)->Option<Vec<(Key,Record)>>{
 if !ensure(h){return None}
 let g=lock();let s=g.as_ref()?;
 let mut rows:Vec<_>=s.entries.iter().filter(|((k,_),r)|*k==kind&&r.owner==owner).map(|(k,r)|(*k,r.clone())).collect();
 rows.sort_by(|a,b|a.1.dim.cmp(&b.1.dim).then_with(||b.1.seen.cmp(&a.1.seen)).then_with(||a.1.name.cmp(&b.1.name)).then_with(||a.1.pos.cmp(&b.1.pos)).then_with(||a.0.cmp(&b.0)));
 Some(rows)
}
fn owned_row(s:&Index,owner:u128,id:u128)->Option<Record>{
 s.entries.get(&(Kind::Maid,id)).filter(|r|r.owner==owner).cloned()
}
pub(crate) fn maid_record(h:&dyn ServerHost,owner:u128,id:u128)->Option<Record>{
 if !ensure(h){return None}owned_row(lock().as_ref()?,owner,id)
}
fn count_unavailable(s:&Index,owner:u128,loaded:&std::collections::HashSet<u128>)->usize{
 s.entries.iter().filter(|((k,id),r)|*k==Kind::Maid&&r.owner==owner&&!loaded.contains(id)).count()
}
pub(crate) fn unavailable_maids(h:&dyn ServerHost,owner:u128,loaded:&std::collections::HashSet<u128>)->Option<usize>{
 if !ensure(h){return None}Some(count_unavailable(lock().as_ref()?,owner,loaded))
}
fn page(s:&mut Index,owner:u128,kind:Kind,count:usize,next:bool)->(usize,usize){
 let total=count.div_ceil(PAGE).max(1);if s.pages.len()>=512&&!s.pages.contains_key(&(owner,kind)){s.pages.clear();}
 let k=s.pages.entry((owner,kind)).or_default();*k=if next{(*k+1)%total}else{0};(*k,total)
}
fn tr(k:&str,args:Vec<Text>)->Text{Text::translate(format!("nclr.touhou_little_maid.{k}"),args)}
fn literal(v:impl ToString)->Text{Text::literal(v.to_string())}
#[derive(Clone,Copy)]struct Scroll(Kind);
#[mod_api::horizon_part]
impl ItemPart for Scroll{
 fn use_item(&self,side:HostSide<'_>,event:&mut UseItemEvent<'_>)->Option<InteractionResult>{
  if event.hand!=Hand::Main{return None}
  let HostSide::Server(h)=side else{return Some(InteractionResult::Consume)};
  if Kind::from_item(&event.stack.item().id(h))!=Some(self.0){return None}
  let p=h.player(event.player)?;if p.is_fake(h)!=Some(false)||p.is_spectator(h)!=Some(false){return None}
  if !ensure(h){let _=p.action_bar(h,super::ui("fox_scroll_unavailable"));return Some(InteractionResult::Consume)}
  if let Some(rows)=owned(h,p.uuid(),self.0){if super::fox_scroll_ui::open(h,p,self.0,&event.stack,&rows){return Some(InteractionResult::SuccessServer);}}
  // Optional payload unavailable: retain the previous compatible private chat fallback.
  let next=p.entity().is_shift_key_down(h)==Some(true);
  let (rows,n,total)={let mut g=lock();let s=g.as_mut()?;let rows=list(s,p.uuid(),self.0);let (n,total)=page(s,p.uuid(),self.0,rows.len(),next);(rows,n,total)};
  let _=p.tell(h,tr(if self.0==Kind::Maid{"fox_scroll_red_header"}else{"fox_scroll_white_header"},vec![literal(rows.len()),literal(n+1),literal(total)]));
  if rows.is_empty(){let _=p.tell(h,super::ui("fox_scroll_empty"));}
  let at=p.entity().position(h);let current=p.level(h).and_then(|l|l.dimension().id(h));
  for r in rows.iter().skip(n*PAGE).take(PAGE){
   let mut args=vec![literal(&r.name),literal(&r.dim),literal(r.pos[0]),literal(r.pos[1]),literal(r.pos[2])];
   let k=if current.as_ref()==Some(&r.dim){if let Some(at)=at{let d=(0..3).map(|i|(at[i]-r.pos[i] as f64).powi(2)).sum::<f64>().sqrt();args.push(literal(d.round() as u64));"fox_scroll_entry_distance"}else{"fox_scroll_entry"}}else{"fox_scroll_entry"};
   let _=p.tell(h,tr(k,args));
  }
  if total>1{let _=p.tell(h,super::ui("fox_scroll_next"));}
  Some(InteractionResult::SuccessServer)
 }
}
pub(crate) fn register(r:&mut dyn Registrar){
 for (id,kind) in [("touhou_little_maid:red_fox_scroll",Kind::Maid),("touhou_little_maid:white_fox_scroll",Kind::Grave)]{
  let key=r.item_key(id);r.item_part(key,Scroll(kind));
 }
}
#[cfg(test)]mod tests{
 use super::*;
 fn row(owner:u128,dim:&str)->Record{Record{owner,dim:dim.into(),pos:[-17,64,0],name:"酒狐".into(),seen:432}}
 #[test]fn durable_owner_bound_index_across_dimensions(){
  let mut s=Index::default();put(&mut s,(Kind::Maid,7),row(1,"minecraft:overworld"));put(&mut s,(Kind::Grave,9),row(1,"minecraft:the_end"));put(&mut s,(Kind::Maid,8),row(2,"minecraft:the_nether"));
  assert_eq!(decode(&encode(&s.entries)),Some(s.entries.clone()));assert_eq!(list(&s,1,Kind::Maid).len(),1);assert_eq!(list(&s,2,Kind::Grave).len(),0);
  put(&mut s,(Kind::Maid,7),row(2,"minecraft:the_nether"));assert!(list(&s,1,Kind::Maid).is_empty());assert_eq!(list(&s,2,Kind::Maid).len(),2);
  remove(&mut s,(Kind::Grave,9));assert!(list(&s,1,Kind::Grave).is_empty());
 }
 #[test]fn portable_maid_migrates_native_key_and_lookup_never_leaks_other_owners(){
  let mut s=Index::default();put(&mut s,(Kind::Maid,5),row(1,"minecraft:overworld"));
  put_maid(&mut s,5,7,row(1,"minecraft:the_nether"));
  assert!(!s.entries.contains_key(&(Kind::Maid,5)));
  assert_eq!(owned_row(&s,1,7).unwrap().dim,"minecraft:the_nether");
  assert!(owned_row(&s,2,7).is_none());
  put(&mut s,(Kind::Maid,9),row(2,"minecraft:the_end"));
  put(&mut s,(Kind::Grave,6),row(1,"minecraft:overworld"));
  put(&mut s,(Kind::Maid,8),row(1,"minecraft:overworld"));
  assert_eq!(count_unavailable(&s,1,&[8].into_iter().collect()),1);
  assert_eq!(count_unavailable(&s,1,&[7,8].into_iter().collect()),0);
  let loaded=decode(&encode(&s.entries)).unwrap();
  assert_eq!(loaded,s.entries);
  assert_eq!(stable_id("00000000000000000000000000000007"),Some(7));
  assert_eq!(stable_id("7"),None);assert_eq!(stable_id("00000000000000000000000000000000"),None);
 }
 #[test]fn malformed_records_refuse_instead_of_destroying_index(){
  let mut s=Index::default();put(&mut s,(Kind::Maid,2),row(1,"minecraft:overworld"));let bytes=encode(&s.entries);
  for i in 0..bytes.len(){assert!(decode(&bytes[..i]).is_none())}let mut v=bytes.clone();v.push(0);assert!(decode(&v).is_none());
  let mut v=bytes.clone();v[4..8].copy_from_slice(&((MAX+1)as u32).to_le_bytes());assert!(decode(&v).is_none());
  assert_eq!(clean_name("a\n\u{00a7}b"),"ab");assert_eq!(clean_name(&"a".repeat(100)).len(),64);
 }
 #[test]fn page_cycles_only_the_same_owner_and_scroll_kind(){
  let mut s=Index::default();assert_eq!(page(&mut s,1,Kind::Maid,21,false),(0,3));assert_eq!(page(&mut s,1,Kind::Maid,21,true),(1,3));assert_eq!(page(&mut s,2,Kind::Maid,21,false),(0,3));assert_eq!(page(&mut s,1,Kind::Grave,1,true),(0,1));assert_eq!(page(&mut s,1,Kind::Maid,21,true),(2,3));assert_eq!(page(&mut s,1,Kind::Maid,21,true),(0,3));
 }
}
