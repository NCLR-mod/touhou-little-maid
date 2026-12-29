//! Source-faithful fairy damage/launch timing on NCLR's real custom-thrown
//! projectile. Do not inflict a second hurt or replace collision with a scan.
//! Upstream 1.20 FairyAttackGoal, EntityFairy, DanmakuShoot, EntityDanmaku and
//! InitDamage (8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6).
use mod_api::*;
use std::{collections::HashMap,sync::{LazyLock,Mutex}};
pub const BULLET:&str="touhou_little_maid:fairy_danmaku";
const TAG:&str="tlm_fairy_danmaku_v1";
const NATIVE_DAMAGE:f32=2.5; // unchanged native entity_type row
const MAX:usize=256;
const LIFETIME:i64=200;
const CLEANUP:usize=32;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Difficulty{Peaceful,Easy,Normal,Hard}
impl Difficulty{
 fn parse(s:&str)->Option<Self>{Some(match s.strip_prefix("minecraft:").unwrap_or(s){"peaceful"=>Self::Peaceful,"easy"=>Self::Easy,"normal"=>Self::Normal,"hard"=>Self::Hard,_=>return None})}
 fn base(self)->f32{match self{Self::Normal=>1.5,Self::Hard=>2.,_=>1.}}
 // Player.hurtServer applies the damage type's living-non-player difficulty
 // scaling BEFORE LivingIncomingDamage. Mobs receive the raw source amount.
 fn player(self,raw:f32)->f32{match self{Self::Peaceful=>0.,Self::Easy=>(raw/2.+1.).min(raw),Self::Normal=>raw,Self::Hard=>raw*1.5}}
}
fn shot_values(distance:f64,difficulty:Difficulty,fan:bool)->Option<(f32,f32)>{
 if !distance.is_finite()||!(0.0..6.0).contains(&distance)||difficulty==Difficulty::Peaceful{return None}
 let factor=(1.-distance/6.)as f32;
 Some((difficulty.base()+factor+if fan{0.5}else{0.},0.2*(factor+1.)))
}
fn damage_ratio(raw:f32,player:bool,difficulty:Difficulty)->Option<f32>{
 if !raw.is_finite()||!(1.0..=3.5).contains(&raw)||difficulty==Difficulty::Peaceful{return None}
 if player{Some(difficulty.player(raw)/difficulty.player(NATIVE_DAMAGE))}else{Some(raw/NATIVE_DAMAGE)}
}
fn dist(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum::<f64>().sqrt()}
fn tagged(h:&dyn ServerHost,e:EntityRef)->bool{e.tags(h).is_some_and(|t|t.iter().any(|v|v==TAG))}
fn encode_owner(owner:&u128)->Result<Compound,AttachmentError>{Ok([("uuid".into(),Tag::String(format!("{owner:032x}").as_str().into()))].into())}
fn decode_owner(d:&Compound)->Result<u128,AttachmentError>{
 match d.get(&"uuid".into()){Some(Tag::String(s))=>u128::from_str_radix(&s.to_string_lossy(),16).ok().filter(|u|*u!=0).ok_or(AttachmentError::Decode),_=>Err(AttachmentError::Decode)}
}
// The damage host can read the causing living body's level-scoped attachment.
// This is identity only, never a durable permission to scale any other shot.
static OWNER:AttachmentType<u128>=AttachmentType{namespace:"touhou_little_maid",name:"fairy_danmaku_owner_v1",default:||0,codec:Some(AttachmentCodec{encode:encode_owner,decode:decode_owner}),copy_on_death:false,sync:false};
#[derive(Clone,Debug)]struct Flight{uuid:u128,owner:u32,owner_uuid:u128,dim:String,start:i64,now:i64,difficulty:Difficulty,raw:f32,spent:bool,departed:bool,revoked:bool}
impl Flight{
 fn expired(&self)->bool{self.now<self.start||self.now.saturating_sub(self.start)>=LIFETIME}
 fn authorized(&self,source:i32,target:i32)->bool{
  source>0&&source as u32==self.owner&&target>0&&target as u32!=self.owner&&!self.revoked&&!self.expired()&&self.difficulty!=Difficulty::Peaceful
 }
}
static FLIGHTS:LazyLock<Mutex<HashMap<u32,Flight>>>=LazyLock::new(||Mutex::new(HashMap::new()));
fn flights()->std::sync::MutexGuard<'static,HashMap<u32,Flight>>{FLIGHTS.lock().unwrap_or_else(|e|e.into_inner())}
pub fn reset(){flights().clear();}
fn verify_owner(h:&mut dyn ServerHost,e:EntityRef,uuid:u128)->bool{
 let holder=Holder::Entity(e.id());
 if OWNER.get_existing(h,holder).ok().flatten()==Some(uuid){return true}
 OWNER.set(h,holder,uuid).is_ok()&&OWNER.get_existing(h,holder).ok().flatten()==Some(uuid)
}
/// Restore real original vector/velocity, not the previous horizontal-only
/// factor and inherited shooter momentum. Native rotation launch supplies its
/// own random inaccuracy; subtract its exact source displacement afterwards.
fn without_inherited(v:[f64;3],motion:[f64;3],ground:bool)->Option<[f64;3]>{
 let a=[v[0]-motion[0],v[1]-if ground{0.}else{motion[1]},v[2]-motion[2]];
 (a.iter().all(|x|x.is_finite()&&x.abs()<=2.)).then_some(a)
}
pub fn shoot(h:&mut dyn ServerHost,e:EntityRef,t:EntityRef){
 let (Some(a),Some(b),Some(l),Some(owner),Some(owner_uuid),Ok(ty),Some(ammo))=(e.position(h),t.position(h),e.level(h),h.living(e),e.uuid(h),Identifier::parse(BULLET),super::maid_items::new_stack(h,"fairy_danmaku"))else{return};
 if owner_uuid==0||t.level(h)!=Some(l)||!verify_owner(h,e,owner_uuid){return}
 let (Some(now),Some(dim),Some(diff),Some(prev),Some(ground),Some(bb))=(l.game_time(h),l.dimension().id(h),l.difficulty(h).and_then(Difficulty::parse),e.previous_position(h),e.on_ground(h),t.bounding_box(h))else{return};
 let fan=l.with_random(h,|r|r.next_float()>0.9).unwrap_or(false);
 let Some((raw,speed))=shot_values(dist(a,b),diff,fan)else{return};
 let angles=if fan{&[-15.,0.,15.][..]}else{&[0.][..]};
 if flights().len().saturating_add(angles.len())>MAX{return}
 let height=bb[1][1]-bb[0][1];if !height.is_finite()||height<=0.01{return}
 let d=[b[0]-a[0],b[1]-a[1]-0.3/height,b[2]-a[2]];
 if !d.iter().all(|x|x.is_finite())||dist(d,[0.;3])<0.001{return}
 let yaw=(-d[0].atan2(d[2])).to_degrees()as f32;let pitch=(-d[1].atan2(d[0].hypot(d[2]))).to_degrees()as f32;
 let motion=std::array::from_fn(|i|a[i]-prev[i]);
 // All three fan rounds are one native transaction. A refused owner, launch,
 // no-save bit, marker, or actual velocity rolls back the incomplete volley.
 let Ok(rows)=h.transaction(|h,_|{
  let mut rows=Vec::new();
  for angle in angles{
   if !e.set_rotation(h,yaw+angle,pitch){return Err(())}
   let p=h.spawn_projectile_from_rotation(owner,&ty,&ammo,0.,speed,0.2).ok_or(())?;
   let shot=p.entity();
   let uuid=shot.uuid(h).filter(|u|*u!=0).ok_or(())?;
   let velocity=without_inherited(shot.velocity(h).ok_or(())?,motion,ground).ok_or(())?;
   if shot.kind(h).map(|k|k.id(h)).as_deref()!=Some(BULLET)||p.owner(h)!=Some(e)||shot.level(h)!=Some(l)
      ||!shot.set_no_gravity(h,true)||!shot.set_saved(h,false)||!shot.add_tag(h,TAG)||!tagged(h,shot)||!shot.set_velocity(h,velocity){return Err(())}
   rows.push((shot.id(),Flight{uuid,owner:e.id(),owner_uuid,dim:dim.clone(),start:now,now,difficulty:diff,raw,spent:false,departed:false,revoked:false}));
  }
  if !e.set_rotation(h,yaw,pitch){return Err(())}
  Ok(rows)
 })else{return};
 for (id,f) in rows{
  if h.entity(id).is_some_and(|v|v.uuid(h)==Some(f.uuid)&&v.level(h)==Some(l)&&tagged(h,v)){flights().insert(id,f);}
 }
 let _=e.play_sound(h,"minecraft:entity.snowball.throw",1.,0.8);
}
/// The native damage event already has the real projectile id even though a
/// thrown item's body was extracted from the flight pass before it lands.
pub fn incoming(h:&mut dyn LevelRandomHost,event:&mut LivingIncomingDamageEvent<'_>)->Flow{
 if event.source.damage_type!="minecraft:thrown"||event.source.direct<=0{return Flow::Continue}
 let Some(f)=({let mut all=flights();all.get_mut(&(event.source.direct as u32)).map(|f|{let old=f.clone();f.spent=true;old})})else{return Flow::Continue};
 if f.spent||!f.authorized(event.source.causing,event.entity){return Flow::Cancel}
 // SDK hit hosts lend causing/victim attachments, not a free mutable world.
 // Missing identity never increases the old native damage. A positive mismatch
 // is a stale/reassigned owner and must not damage the new target.
 match OWNER.get_existing(h,Holder::Entity(f.owner)){
  Ok(Some(uuid)) if uuid==f.owner_uuid=>{},
  Ok(Some(_))=>return Flow::Cancel,
  _=>return Flow::Continue,
 }
 let Some(ratio)=damage_ratio(f.raw,event.kind=="minecraft:player",f.difficulty)else{return Flow::Cancel};
 // Scale native original AND current amounts, before shield/armor/bauble
 // reductions. Easy difficulty has a non-linear min(raw/2+1,raw) curve.
 let _=event.container.scale_original(ratio);
 Flow::Continue
}
/// Native join may fire at root transaction commit or for a saved entity.
/// Preserve only the actual already-tracked UUID; no old save grants damage.
pub fn join(h:&mut dyn ServerHost,event:&EntityJoinLevelEvent<'_>)->bool{
 if event.kind==BULLET{
  let e=h.entity(event.entity);let existing=flights().get(&event.entity).cloned();
  let same=existing.as_ref().is_some_and(|f|e.is_some_and(|v|v.uuid(h)==Some(f.uuid))&&f.dim==event.dimension);
  if !same{flights().remove(&event.entity);}
  return event.loaded_from_disk&&e.is_some_and(|v|tagged(h,v));
 }
 if event.kind==super::fairy::FAIRY{
  let uuid=h.entity(event.entity).and_then(|v|v.uuid(h));
  for f in flights().values_mut().filter(|f|f.owner==event.entity){if uuid!=Some(f.owner_uuid)||f.dim!=event.dimension||event.loaded_from_disk{f.revoked=true;}}
 }
 // A new row of another kind must not retain a recycled projectile id.
 flights().remove(&event.entity);false
}
pub fn leave(event:&EntityLeaveLevelEvent<'_>){
 let mut all=flights();
 if event.kind==BULLET{if let Some(f)=all.get_mut(&event.entity).filter(|f|f.dim==event.dimension){f.departed=true;}}
 else if event.kind==super::fairy::FAIRY{for f in all.values_mut().filter(|f|f.owner==event.entity&&f.dim==event.dimension){f.revoked=true;}}
}
// Only expired/spent/departed/revoked records need actual world queries;
// sweep a few other handles every 10 ticks, bounded even in dense fights.
pub fn maintain(h:&mut dyn ServerHost,l:LevelRef,post:bool){
 if flights().is_empty(){return}
 let (Some(now),Some(dim),Some(diff))=(l.game_time(h),l.dimension().id(h),l.difficulty(h).and_then(Difficulty::parse))else{return};
 let (due,check)={
  let mut all=flights();let mut due=Vec::new();let mut check=Vec::new();
  for (&id,f) in all.iter_mut().filter(|(_,f)|f.dim==dim){
   f.now=now;f.difficulty=diff;
   if f.spent||f.expired()||f.revoked||diff==Difficulty::Peaceful||(post&&f.departed){due.push((id,f.uuid,true));}
   else if post&&now%10==0{check.push((id,f.uuid,false));}
  }
  due.sort_unstable_by_key(|r|r.0);due.truncate(CLEANUP);
  check.sort_unstable_by_key(|r|r.0);
  if !check.is_empty(){let first=((now/10)as usize).wrapping_mul(16)%check.len();check.rotate_left(first);check.truncate(16);}
  (due,check)
 };
 for (id,uuid,remove) in due.into_iter().chain(check){
  let actual=h.entity(id).filter(|v|v.uuid(h)==Some(uuid)&&v.level(h)==Some(l)&&v.kind(h).is_some_and(|k|k.id(h)==BULLET)&&tagged(h,*v));
  let done=match actual{
   None=>true,
   Some(v) if remove=>v.discard(h),
   Some(v)=>{let owner=flights().get(&id).cloned();owner.is_some_and(|f|h.projectile(v).and_then(|p|p.owner(h)).is_none_or(|o|o.id()!=f.owner||o.uuid(h)!=Some(f.owner_uuid)))&&v.discard(h)}
  };
  if done{let mut all=flights();if all.get(&id).is_some_and(|f|f.uuid==uuid){all.remove(&id);}}
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn source_distance_difficulty_fan_and_velocity(){
  assert_eq!(shot_values(0.,Difficulty::Easy,false),Some((2.,0.4)));
  assert_eq!(shot_values(3.,Difficulty::Normal,false),Some((2.,0.3)));
  assert_eq!(shot_values(3.,Difficulty::Hard,true),Some((3.,0.3)));
  assert_eq!(shot_values(0.,Difficulty::Hard,true),Some((3.5,0.4)));
  assert!(shot_values(6.,Difficulty::Normal,false).is_none());assert!(shot_values(f64::NAN,Difficulty::Normal,false).is_none());
  assert!(shot_values(1.,Difficulty::Peaceful,false).is_none());
  assert!((damage_ratio(1.,true,Difficulty::Easy).unwrap()*2.25-1.).abs()<1e-6);
  assert!((damage_ratio(3.5,true,Difficulty::Hard).unwrap()*3.75-5.25).abs()<1e-6);
  assert!((damage_ratio(3.,false,Difficulty::Hard).unwrap()*2.5-3.).abs()<1e-6);
 }
 #[test]fn native_momentum_correction_and_scoped_owner(){
  let v=without_inherited([0.4,0.3,0.2],[0.1,0.1,-0.1],false).unwrap();
  for (v,w) in v.into_iter().zip([0.3,0.2,0.3]){assert!((v-w).abs()<1e-10);}
  let v=without_inherited([0.4,0.3,0.2],[0.1,0.1,-0.1],true).unwrap();assert_eq!(v[1],0.3);
  let owner=0x1234abcdefu128;assert_eq!(decode_owner(&encode_owner(&owner).unwrap()),Ok(owner));
  let mut f=Flight{uuid:8,owner:2,owner_uuid:owner,dim:"minecraft:overworld".into(),start:100,now:299,difficulty:Difficulty::Normal,raw:2.,spent:false,departed:false,revoked:false};
  assert!(f.authorized(2,3));assert!(!f.authorized(3,4));assert!(!f.authorized(2,2));
  f.departed=true;assert!(f.authorized(2,3)); // legitimate native hit may extract projectile first
  f.now=300;assert!(!f.authorized(2,3));f.now=150;f.revoked=true;assert!(!f.authorized(2,3));
 }
 #[derive(Default)]struct HitStore{maps:HashMap<u32,Attachments>}
 impl AttachmentHost for HitStore{
  fn attachments(&mut self,holder:Holder,_:AttachmentAccess)->Result<&mut Attachments,AttachmentError>{
   match holder{Holder::Entity(id)=>self.maps.get_mut(&id).ok_or(AttachmentError::MissingHolder),_=>Err(AttachmentError::MissingHolder)}
  }
  fn read_only_attachments(&self,holder:Holder)->Option<&Attachments>{
   match holder{Holder::Entity(id)=>self.maps.get(&id),_=>None}
  }
 }
 impl LevelHost for HitStore{}
 impl LevelRandomHost for HitStore{fn attachments(&mut self)->&mut dyn AttachmentStore{self}}
 #[test]fn actual_incoming_hook_scales_only_exact_live_shot_once(){
  let owner=97090u32;let shot=97091u32;let owner_uuid=1234u128;
  let mut map=Attachments::default();
  OWNER.set(&mut map,Holder::Entity(owner),owner_uuid).unwrap();
  let mut h=HitStore{maps:[(owner,map)].into()};
  let f=Flight{uuid:5432,owner,owner_uuid,dim:"minecraft:overworld".into(),start:100,now:101,difficulty:Difficulty::Easy,raw:1.5,spent:false,departed:true,revoked:false};
  flights().insert(shot,f.clone());
  let victim=Victim{position:[1.,64.,2.],view:[0.,0.,1.]};
  let call=|h:&mut HitStore,direct:u32,causing:u32,kind:&str,damage:&str,base:f32|{
   let source=HurtSource{damage_type:damage,causing:causing as i32,direct:direct as i32,position:None};
   let mut c=DamageContainer::new(base);
   let flow=incoming(h,&mut LivingIncomingDamageEvent{entity:97092,kind,source:&source,victim:&victim,weapon:None,container:&mut c,cancelled:false});
   (flow,c.original())
  };
  let (flow,amount)=call(&mut h,shot+7,owner,"minecraft:player","minecraft:thrown",2.25);assert!(matches!(flow,Flow::Continue));assert_eq!(amount,2.25);
  let (flow,amount)=call(&mut h,shot,owner,"minecraft:player","minecraft:arrow",2.25);assert!(matches!(flow,Flow::Continue));assert_eq!(amount,2.25);
  let (flow,amount)=call(&mut h,shot,owner,"minecraft:player","minecraft:thrown",2.25);assert!(matches!(flow,Flow::Continue));assert!((amount-1.5).abs()<1e-6);
  let (flow,_)=call(&mut h,shot,owner,"minecraft:player","minecraft:thrown",2.25);assert!(matches!(flow,Flow::Cancel));
  flights().insert(shot,f.clone());let (flow,_)=call(&mut h,shot,owner+1,"minecraft:player","minecraft:thrown",2.25);assert!(matches!(flow,Flow::Cancel));
  let mut replacement=Attachments::default();OWNER.set(&mut replacement,Holder::Entity(owner),owner_uuid+1).unwrap();
  h.maps.insert(owner,replacement);flights().insert(shot,f.clone());let (flow,_)=call(&mut h,shot,owner,"minecraft:player","minecraft:thrown",2.25);assert!(matches!(flow,Flow::Cancel));
  h.maps.clear();flights().insert(shot,f);let (flow,amount)=call(&mut h,shot,owner,"minecraft:player","minecraft:thrown",2.25);assert!(matches!(flow,Flow::Continue));assert_eq!(amount,2.25);
  flights().remove(&shot);
 }
 #[test]fn native_container_preserves_other_multipliers(){
  let mut c=DamageContainer::new(2.25);c.set_new_damage(1.125);
  c.scale_original(damage_ratio(1.5,true,Difficulty::Easy).unwrap()).unwrap();
  assert!((c.original()-1.5).abs()<1e-6);assert!((c.new_damage()-0.75).abs()<1e-6);
 }
}
