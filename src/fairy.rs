//! Bounded night fairy encounters using native flight and real thrown danmaku.
use mod_api::*;
use std::{collections::{HashMap,HashSet},sync::Mutex};
pub const FAIRY:&str="touhou_little_maid:fairy";
const BULLET:&str="touhou_little_maid:fairy_danmaku";
pub static INITIAL:AttachmentType<bool>=AttachmentType{namespace:"touhou_little_maid",name:"initial_soul_slab",default:||false,codec:Some(AttachmentCodec{encode:|v|Ok([("given".into(),Tag::Byte(i8::from(*v)))].into()),decode:|d|match d.get(&"given".into()){Some(Tag::Byte(v))=>Ok(*v!=0),_=>Err(AttachmentError::Decode)}}),copy_on_death:true,sync:false};
fn kind(h:&dyn Host,e:EntityRef)->Option<String>{e.kind(h).map(|k|k.id(h))}
fn sq(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum()}
// 18 original hair colours, plus alternate named visual, in both adult and
// baby model sets. Existing worlds obtain a variant once, never on reload.
static VARIANT:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"fairy_original_variant",default:||0,codec:Some(AttachmentCodec{encode:|v|Ok([("variant".into(),Tag::Int(*v))].into()),decode:|d|match d.get(&"variant".into()){Some(Tag::Int(n))=>Ok((*n).clamp(0,37)),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:true};
fn variant(h:&mut dyn ServerHost,id:u32)->i32{VARIANT.get_existing(h,Holder::Entity(id)).ok().flatten().unwrap_or(0).clamp(0,37)}
fn baby(n:i32)->bool{n>=19}
fn assign(h:&mut dyn ServerHost,e:EntityRef){
 let holder=Holder::Entity(e.id());let existing=VARIANT.get_existing(h,holder).ok().flatten();
 let n=if let Some(n)=existing{n}else{
  let Some(l)=e.level(h)else{return};
  let Some((color,special,small))=l.with_random(h,|r|(r.next_int_bound(18).unwrap_or(0),r.next_int_bound(20).ok()==Some(0),r.next_int_bound(10).ok()==Some(0)))else{return};
  let special=special&&matches!(e.custom_name(h),Ok(None));let index=(if special{18}else{color})+if small{19}else{0};
  if VARIANT.set(h,holder,index).is_err(){return}
  if special{let _=e.set_custom_name(h,Some(Text::literal("rick")));let _=e.set_custom_name_visible(h,true);}index
 };
 if baby(n){if let Some(l)=h.living(e){let _=l.set_attribute_base(h,"minecraft:scale",0.75);}}
}
pub fn join(h:&mut dyn ServerHost,e:EntityRef){
 assign(h,e);
 if let Some(m)=h.mob(e){
  for g in m.goals(h).unwrap_or_default(){let _=m.remove_goal(h,g.id);}
  for g in m.target_goals(h).unwrap_or_default(){let _=m.remove_target_goal(h,g.id);}
  let _=m.set_can_pick_up_loot(h,false);
 }
}
pub fn drop_power(h:&mut dyn ServerHost,id:u32){
 let Some(e)=h.entity(id)else{return};
 let (Some(l),Some(p),Some(mut s))=(e.level(h),e.position(h),super::maid_items::new_stack(h,"power_point"))else{return};
 if s.set_count(if baby(variant(h,id)){4}else{2}).is_err(){return}
 let Some(s)=super::maid_items::tagged(h,s,[("fairy_orb".into(),Tag::Int(1))].into())else{return};
 let _=l.spawn_item(h,p[0],p[1]+0.3,p[2],s,20);
}
fn player_ok(h:&dyn ServerHost,p:PlayerRef,l:LevelRef)->bool{
 p.level(h)==Some(l)&&p.is_fake(h)==Some(false)&&matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Adventure))
}
fn candidate(h:&dyn ServerHost,l:LevelRef,p:[f64;3],time:i64)->Option<[f64;3]>{
 // Select a bounded, safe loaded location 18–28 blocks from player.
 let dir=(time as f64*0.037).sin()*std::f64::consts::PI;
 let x=(p[0]+dir.cos()*22.).floor();
 let z=(p[2]+dir.sin()*22.).floor();
 for dy in [0.,1.,-1.,2.,-2.,3.,-3.]{
  let y=p[1].floor()+dy;
  let q=[x as i32,y as i32,z as i32];
  if l.block_face_sturdy(h,[q[0],q[1]-1,q[2]],BlockFace::Up,SupportType::Full)!=Some(true){continue}
  if !(0..3).all(|k|l.block(h,[q[0],q[1]+k,q[2]]).is_some_and(|b|b.id(h)=="minecraft:air")){continue}
  let spawn=[q[0],q[1]+1,q[2]];if l.brightness(h,LightLayer::Block,spawn)!=Some(0){continue}
  let night=l.day_time(h).is_some_and(|t|(13000..23000).contains(&t.rem_euclid(24000)));if !night&&l.brightness(h,LightLayer::Sky,spawn).is_none_or(|n|n>7){continue}
  return Some([x+0.5,y+1.0,z+0.5])
 }
 None
}
fn shoot(h:&mut dyn ServerHost,e:EntityRef,t:EntityRef){
 let (Some(a),Some(b),Some(l),Ok(ty),Some(ammo))=(e.eye_position(h),t.eye_position(h),h.living(e),Identifier::parse(BULLET),super::maid_items::new_stack(h,"fairy_danmaku"))else{return};
 let d: [f64;3]=std::array::from_fn(|i|b[i]-a[i]);let yaw=(-d[0].atan2(d[2])).to_degrees() as f32;let pitch=(-d[1].atan2(d[0].hypot(d[2]))).to_degrees() as f32;
 let _=e.set_rotation(h,yaw,pitch);
 let fan=e.level(h).and_then(|level|level.with_random(h,|r|r.next_int_bound(10).ok()==Some(0))).unwrap_or(false);
 let factor=(1.-(d[0].hypot(d[2])/6.)).clamp(0.,1.) as f32;
 for angle in if fan{&[-15.,0.,15.][..]}else{&[0.][..]}{
  let _=e.set_rotation(h,yaw+angle,pitch);
  if let Some(projectile)=h.spawn_projectile_from_rotation(l,&ty,&ammo,0.,0.2*(factor+1.),0.2){let _=projectile.entity().set_no_gravity(h,true);}
 }
 let _=e.set_rotation(h,yaw,pitch);
 let _=e.play_sound(h,"minecraft:block.amethyst_block.hit",0.5,1.4);
}
pub fn tick(h:&mut dyn ServerHost,l:LevelRef){
 let Some(time)=l.game_time(h)else{return};if time%10!=0{return}
 if matches!(l.difficulty(h),None|Some("peaceful"|"minecraft:peaceful")){return}
 let players=h.players().server_players().into_iter().filter(|p|player_ok(h,*p,l)).take(8).collect::<Vec<_>>();
 let mut updated=HashSet::new();
 for p in players.iter().copied(){
  let Some(a)=p.entity().position(h)else{continue};
  let Some(near)=l.entities_in(h,a.map(|x|x-32.),a.map(|x|x+32.))else{continue};
  let fairies=near.iter().copied().filter(|e|kind(h,*e).as_deref()==Some(FAIRY)).take(8).collect::<Vec<_>>();
  if time%200==0&&l.dimension().id(h).as_deref()==Some("minecraft:overworld")&&fairies.len()<2&&((time/200+p.entity().id() as i64)%3==0){
   if let Some(site)=candidate(h,l,a,time+p.entity().id() as i64){if !super::scarecrow::protects(h,l,site.map(|v|v.floor() as i32)){let _=l.spawn_mob(h,FAIRY,site,SpawnReason::Natural);}}
  }
  for e in fairies{
   if !updated.insert(e.id())||updated.len()>12||e.is_alive(h)!=Some(true){continue}
   let Some(pos)=e.position(h)else{continue};
   let t=near.iter().copied().filter(|x|x.id()!=e.id()&&x.is_alive(h)==Some(true)&&
    (players.iter().any(|p|p.entity()==*x)||matches!(kind(h,*x).as_deref(),Some(super::MAID|"minecraft:iron_golem"))))
    .filter_map(|x|Some((x,x.position(h)?))).filter(|(_,x)|sq(pos,*x)<400.).min_by(|a,b|sq(pos,a.1).total_cmp(&sq(pos,b.1)));
   let Some((t,b))=t else{clear_attack(e.id());continue};
   let d=sq(pos,b).sqrt();let line=e.eye_position(h).zip(t.eye_position(h)).is_some_and(|(x,y)|l.line_of_sight(h,x,y)==Some(true));
   if let Some(m)=h.mob(e){let _=m.look_at(h,b);}
   // Maintain distance like the original flying ranged mob. Native movement
   // and collision remain enabled; don't teleport through blocks.
   let pace=if baby(variant(h,e.id())){0.228}else{0.19};
   if d>5.8||!line{let _=e.set_velocity(h,[(b[0]-pos[0])/d.max(1.)*pace,((b[1]+1.5-pos[1])*0.10).clamp(-0.13,0.13),(b[2]-pos[2])/d.max(1.)*pace]);}
   else if d<3.{let _=e.set_velocity(h,[(pos[0]-b[0])/d.max(1.)*0.13,0.03,(pos[2]-b[2])/d.max(1.)*0.13]);}
   if line&&d<6.0{if attack_ready(e.id(),t.id(),time){shoot(h,e,t);}}else{clear_attack(e.id());}
  }
 }
}

// Continuous close-range attack timer: sampled every ten ticks, and reset on
// loss of line of sight/target. Never catch up by firing multiple times.
static ATTACK:Mutex<Option<HashMap<u32,(u32,i64,u8)>>>=Mutex::new(None);
fn clear_attack(id:u32){if let Some(m)=ATTACK.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){m.remove(&id);}}
fn attack_ready(id:u32,target:u32,now:i64)->bool{let mut g=ATTACK.lock().unwrap_or_else(|e|e.into_inner());let m=g.get_or_insert_with(HashMap::new);if m.len()>=128{m.retain(|_,(_,t,_)|now-*t<=40);if m.len()>=128{m.clear();}}let c=m.entry(id).or_insert((target,now,0));if c.0!=target||now-c.1!=10{*c=(target,now,0);}else{c.1=now;c.2=c.2.saturating_add(10);}if c.2>=20{c.2=0;true}else{false}}
const MODELS:[&str;3]=["body","wing_left","wing_right"];
static MESH:Mutex<Option<HashMap<i32,[Option<ModelRef>;3]>>>=Mutex::new(None);
static SEEN:Mutex<Option<HashSet<u32>>>=Mutex::new(None);
static CLIENT:Mutex<Option<HashMap<u32,i32>>>=Mutex::new(None);
static CURSOR:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
fn mesh_id(n:i32,k:usize)->String{if n==0{return format!("touhou_little_maid:fairy/{}",MODELS[k])}let category=if baby(n){"baby"}else{"adult"};format!("touhou_little_maid:fairy/{category}_{}_{}",n%19,MODELS[k])}
pub fn models()->Vec<String>{(0..38).flat_map(|n|(0..3).map(move|m|mesh_id(n,m))).collect()}
pub fn refresh(h:&dyn ClientHost){
 let mut rows=[None;3];for (k,row) in rows.iter_mut().enumerate(){if let Some(id)=Identifier::parse_namespaced(&mesh_id(0,k)){*row=h.render_assets().model(&id).ok();}}
 *MESH.lock().unwrap_or_else(|e|e.into_inner())=Some([(0,rows)].into());
 *CLIENT.lock().unwrap_or_else(|e|e.into_inner())=None;
}
pub fn client_tick(h:&mut dyn ClientHost){
 let seen=SEEN.lock().unwrap_or_else(|e|e.into_inner()).take().unwrap_or_default();let mut states=HashMap::new();let mut want=vec![0];
 for id in seen.into_iter().take(128){if h.entity(id).is_none(){continue}let n=VARIANT.get_existing(h,Holder::Entity(id)).ok().flatten().unwrap_or(0).clamp(0,37);states.insert(id,n);if !want.contains(&n){want.push(n);}}
 let idx=CURSOR.fetch_add(1,std::sync::atomic::Ordering::Relaxed)%(want.len()*3);let (n,k)=(want[idx/3],idx%3);
 let missing=MESH.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&n)).is_none_or(|r|r[k].is_none());
 if missing{if let Some(id)=Identifier::parse_namespaced(&mesh_id(n,k)){if let Ok(model)=h.render_assets().model(&id){MESH.lock().unwrap_or_else(|e|e.into_inner()).get_or_insert_with(HashMap::new).entry(n).or_insert([None;3])[k]=Some(model);}}}
 *CLIENT.lock().unwrap_or_else(|e|e.into_inner())=Some(states);
}
pub struct FairyRenderer;
impl EntityRenderer for FairyRenderer{
 fn submit(&self,e:&EntityRenderState,d:&mut dyn BlockEntityDrawContext)->Result<(),String>{
  SEEN.lock().unwrap_or_else(|e|e.into_inner()).get_or_insert_with(HashSet::new).insert(e.id);
  let n=CLIENT.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&e.id)).copied().unwrap_or(0);
  let (mesh,small)={let g=MESH.lock().unwrap_or_else(|e|e.into_inner());let Some(m)=g.as_ref()else{return Ok(())};let ready=|v:i32|{let r=m.get(&v)?;Some([r[0]?,r[1]?,r[2]?])};if let Some(v)=ready(n){(v,baby(n))}else if let Some(v)=ready(0){(v,false)}else{return Ok(())}};
  let yaw=e.living.map_or(e.yaw,|l|l.body_rot);
  d.push();d.rotate_about([0.,1.,0.],-yaw,[0.;3]);
  let result=(||{
   d.model(mesh[0],0xffffffff)?;
   let flap=(e.age*0.95).sin()*25.;
   for (i,sign) in [(1,1.),(2,-1.)]{d.push();let pivot=if small{[-sign/24.,10./24.,-2./24.]}else{[-sign/24.,14./24.,-5./24.]};d.rotate_about([0.,1.,0.],flap*sign,pivot);let r=d.model(mesh[i],0xffffffff);d.pop();r?;}
   Ok::<(),ModelError>(())
  })();
  d.pop();let _=result;Ok(())
 }
}
#[test]fn original_fairy_variants(){assert_eq!(models().len(),114);assert!(!baby(18));assert!(baby(19));assert_eq!(mesh_id(37,0),"touhou_little_maid:fairy/baby_18_body");}
#[test]fn fairy_cadence_requires_continuous_range(){let id=901;clear_attack(id);assert!(!attack_ready(id,3,10));assert!(!attack_ready(id,3,20));assert!(attack_ready(id,3,30));assert!(!attack_ready(id,3,50));assert!(!attack_ready(id,4,60));clear_attack(id);}
