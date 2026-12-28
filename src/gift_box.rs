//! Original altar reward: an unopened cake box, followed by three interaction
//! stages. Its geometry/texture come from the original licensed project.
use mod_api::*;
pub const KIND:&str="touhou_little_maid:box";
static STAGE:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"box_stage",default:||0,codec:Some(AttachmentCodec{encode:|n|Ok([("stage".into(),Tag::Int(*n))].into()),decode:|d|match d.get(&"stage".into()){Some(Tag::Int(n))=>Ok((*n).clamp(0,2)),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:true};
static OPEN_AT:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"box_timer",default:||0,codec:Some(AttachmentCodec{encode:|n|Ok([("time".into(),Tag::Int(*n))].into()),decode:|d|match d.get(&"time".into()){Some(Tag::Int(n))=>Ok(*n),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:false};
pub fn join(h:&mut dyn ServerHost,e:EntityRef){
 if let Some(m)=h.mob(e){let _=m.set_no_ai(h,true);let _=m.set_persistence_required(h);let _=m.set_can_pick_up_loot(h,false);}
 let _=e.set_invulnerable(h,true);
}
fn release(h:&mut dyn ServerHost,e:EntityRef)->bool{
 let (Some(at),Some(l))=(e.position(h),e.level(h))else{return false};
 let Some(maid)=l.spawn_mob(h,super::MAID,at,SpawnReason::MobSummoned)else{return false};
 if e.discard(h){let _=maid.play_sound(h,"minecraft:block.amethyst_block.chime",0.8,1.2);true}else{let _=maid.discard(h);false}
}
pub fn interact(h:&mut dyn ServerHost,e:EntityRef,p:PlayerRef,hand:Hand)->bool{
 if hand!=Hand::Main||p.is_spectator(h)!=Some(false)||p.is_fake(h)!=Some(false){return true}
 let holder=Holder::Entity(e.id());let stage=STAGE.get_existing(h,holder).ok().flatten().unwrap_or(0);
 if stage>=2{return release(h,e)}
 let _=STAGE.set(h,holder,stage+1);if stage==1{let _=OPEN_AT.set(h,holder,100);}
 let _=e.play_sound(h,"minecraft:block.wooden_door.open",0.7,1.1);
 let _=p.action_bar(h,Text::literal(format!("蛋糕盒 {}/3",stage+1)));true
}
pub fn tick(h:&mut dyn ServerHost,near:&[EntityRef]){
 for e in near.iter().copied().filter(|e|e.kind(h).is_some_and(|k|k.id(h)==KIND)).take(8).collect::<Vec<_>>(){
  let holder=Holder::Entity(e.id());if STAGE.get_existing(h,holder).ok().flatten()!=Some(2){continue}
  let t=OPEN_AT.get_existing(h,holder).ok().flatten().unwrap_or(100);
  if t<=10{release(h,e);}else{let _=OPEN_AT.set(h,holder,t-10);}
 }
}
static MESH:std::sync::Mutex<Option<[ModelRef;2]>>=std::sync::Mutex::new(None);
pub fn models()->Vec<String>{["box_body","box_top"].iter().map(|s|format!("touhou_little_maid:fairy/{s}")).collect()}
pub fn refresh(h:&dyn ClientHost){
 let mut m=Vec::new();for name in models(){let Some(id)=Identifier::parse_namespaced(&name)else{return};let Ok(v)=h.render_assets().model(&id)else{return};m.push(v);}
 *MESH.lock().unwrap_or_else(|e|e.into_inner())=m.try_into().ok();
}
pub struct Renderer;
impl EntityRenderer for Renderer{fn submit(&self,e:&EntityRenderState,d:&mut dyn BlockEntityDrawContext)->Result<(),String>{
 let Some(m)=*MESH.lock().unwrap_or_else(|e|e.into_inner())else{return Err("cake box mesh not ready".into())};
 d.push();d.rotate_about([0.,1.,0.],-e.yaw,[0.;3]);let r=d.model(m[0],0xffffffff).and_then(|_|d.model(m[1],0xffffffff));d.pop();r.map_err(|err|format!("{err:?}"))
}}

pub fn tick_level(h:&mut dyn ServerHost,level:LevelRef){
 let mut boxes=std::collections::HashSet::new();
 for p in h.players().server_players().into_iter().filter(|p|p.level(h)==Some(level)).take(8).collect::<Vec<_>>(){
  if let Some(at)=p.entity().position(h){if let Some(es)=level.entities_in(h,at.map(|x|x-24.),at.map(|x|x+24.)){let v=es.into_iter().filter(|e|e.kind(h).is_some_and(|k|k.id(h)==KIND)&&boxes.insert(e.id())).take(8).collect::<Vec<_>>();tick(h,&v);}}
 }
}
