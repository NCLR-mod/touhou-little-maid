//! Bounded night fairy encounters using native flight and real thrown danmaku.
use mod_api::*;
pub const FAIRY:&str="touhou_little_maid:fairy";
const BULLET:&str="touhou_little_maid:fairy_danmaku";
pub static INITIAL:AttachmentType<bool>=AttachmentType{namespace:"touhou_little_maid",name:"initial_soul_slab",default:||false,codec:Some(AttachmentCodec{encode:|v|Ok([("given".into(),Tag::Byte(i8::from(*v)))].into()),decode:|d|match d.get(&"given".into()){Some(Tag::Byte(v))=>Ok(*v!=0),_=>Err(AttachmentError::Decode)}}),copy_on_death:true,sync:false};
fn kind(h:&dyn Host,e:EntityRef)->Option<String>{e.kind(h).map(|k|k.id(h))}
fn sq(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum()}
pub fn join(h:&mut dyn ServerHost,e:EntityRef){
 if let Some(m)=h.mob(e){
  for g in m.goals(h).unwrap_or_default(){let _=m.remove_goal(h,g.id);}
  for g in m.target_goals(h).unwrap_or_default(){let _=m.remove_target_goal(h,g.id);}
  let _=m.set_can_pick_up_loot(h,false);
 }
}
pub fn drop_power(h:&mut dyn ServerHost,id:u32){
 let Some(e)=h.entity(id)else{return};
 let (Some(l),Some(p),Some(mut s))=(e.level(h),e.position(h),super::maid_items::new_stack(h,"power_point"))else{return};
 if s.set_count(2).is_err(){return}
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
  return Some([x+0.5,y+1.0,z+0.5])
 }
 None
}
fn shoot(h:&mut dyn ServerHost,e:EntityRef,t:EntityRef){
 let (Some(a),Some(b),Some(l),Ok(ty),Some(ammo))=(e.eye_position(h),t.eye_position(h),h.living(e),Identifier::parse(BULLET),super::maid_items::new_stack(h,"fairy_danmaku"))else{return};
 let d: [f64;3]=std::array::from_fn(|i|b[i]-a[i]);let yaw=(-d[0].atan2(d[2])).to_degrees() as f32;let pitch=(-d[1].atan2(d[0].hypot(d[2]))).to_degrees() as f32;
 let _=e.set_rotation(h,yaw,pitch);
 let fan=e.id()%2==0;
 for angle in if fan{&[-15.,0.,15.][..]}else{&[0.][..]}{
  let _=e.set_rotation(h,yaw+angle,pitch);
  let _=h.spawn_projectile_from_rotation(l,&ty,&ammo,0.,0.75,0.15);
 }
 let _=e.set_rotation(h,yaw,pitch);
 let _=e.play_sound(h,"minecraft:block.amethyst_block.hit",0.5,1.4);
}
pub fn tick(h:&mut dyn ServerHost,l:LevelRef){
 let Some(time)=l.game_time(h)else{return};if time%10!=0{return}
 if matches!(l.difficulty(h),None|Some("peaceful"|"minecraft:peaceful")){return}
 let players=h.players().server_players().into_iter().filter(|p|player_ok(h,*p,l)).take(8).collect::<Vec<_>>();
 let mut updated=std::collections::HashSet::new();let night=l.day_time(h).is_some_and(|t|(13000..23000).contains(&t.rem_euclid(24000)));
 for p in players.iter().copied(){
  let Some(a)=p.entity().position(h)else{continue};
  let Some(near)=l.entities_in(h,a.map(|x|x-32.),a.map(|x|x+32.))else{continue};
  let fairies=near.iter().copied().filter(|e|kind(h,*e).as_deref()==Some(FAIRY)).take(8).collect::<Vec<_>>();
  if night&&time%200==0&&l.dimension().id(h).as_deref()==Some("minecraft:overworld")&&fairies.len()<2&&((time/200+p.entity().id() as i64)%3==0){
   if let Some(site)=candidate(h,l,a,time+p.entity().id() as i64){let _=l.spawn_mob(h,FAIRY,site,SpawnReason::Natural);}
  }
  for e in fairies{
   if !updated.insert(e.id())||updated.len()>12||e.is_alive(h)!=Some(true){continue}
   let Some(pos)=e.position(h)else{continue};
   let t=near.iter().copied().filter(|x|x.id()!=e.id()&&x.is_alive(h)==Some(true)&&
    (players.iter().any(|p|p.entity()==*x)||matches!(kind(h,*x).as_deref(),Some(super::MAID|"minecraft:iron_golem"))))
    .filter_map(|x|Some((x,x.position(h)?))).filter(|(_,x)|sq(pos,*x)<400.).min_by(|a,b|sq(pos,a.1).total_cmp(&sq(pos,b.1)));
   let Some((t,b))=t else{continue};
   let d=sq(pos,b).sqrt();let line=e.eye_position(h).zip(t.eye_position(h)).is_some_and(|(x,y)|l.line_of_sight(h,x,y)==Some(true));
   if let Some(m)=h.mob(e){let _=m.look_at(h,b);}
   // Maintain distance like the original flying ranged mob. Native movement
   // and collision remain enabled; don't teleport through blocks.
   if d>7.||!line{let _=e.set_velocity(h,[(b[0]-pos[0])/d.max(1.)*0.19,((b[1]+1.5-pos[1])*0.10).clamp(-0.13,0.13),(b[2]-pos[2])/d.max(1.)*0.19]);}
   else if d<3.{let _=e.set_velocity(h,[(pos[0]-b[0])/d.max(1.)*0.13,0.03,(pos[2]-b[2])/d.max(1.)*0.13]);}
   if line&&d<14.&&time%40==0{shoot(h,e,t);}
  }
 }
}

const MODELS:[&str;3]=["body","wing_left","wing_right"];
static MESH:std::sync::Mutex<Option<[ModelRef;3]>>=std::sync::Mutex::new(None);
pub fn models()->Vec<String>{MODELS.iter().map(|m|format!("touhou_little_maid:fairy/{m}")).collect()}
pub fn refresh(h:&dyn ClientHost){
 let mut values=Vec::new();
 for name in models(){let Some(id)=Identifier::parse_namespaced(&name)else{return};let Ok(m)=h.render_assets().model(&id)else{return};values.push(m);}
 *MESH.lock().unwrap_or_else(|e|e.into_inner())=values.try_into().ok();
}
pub struct FairyRenderer;
impl EntityRenderer for FairyRenderer{
 fn submit(&self,e:&EntityRenderState,d:&mut dyn BlockEntityDrawContext)->Result<(),String>{
  let Some(mesh)=*MESH.lock().unwrap_or_else(|e|e.into_inner())else{return Err("fairy mesh not ready".into())};
  let yaw=e.living.map_or(e.yaw,|l|l.body_rot);
  d.push();d.rotate_about([0.,1.,0.],-yaw,[0.;3]);
  let result=(||{
   d.model(mesh[0],0xffffffff)?;
   let flap=(e.age*0.95).sin()*25.;
   for (i,sign) in [(1,1.),(2,-1.)]{d.push();d.rotate_about([0.,1.,0.],flap*sign,[-sign/24.,14./24.,-5./24.]);let r=d.model(mesh[i],0xffffffff);d.pop();r?;}
   Ok::<(),ModelError>(())
  })();
  d.pop();result.map_err(|err|format!("{err:?}"))
 }
}
