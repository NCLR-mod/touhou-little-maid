// Original maid crossbow: a real offhand rocket, adaptive flight, actual star
// effects and radius. NCLR's explosion source for native rockets cannot
// identify the maid, so the carrier is explicitly starless; this module
// exclusively handles the original star data and hostile-only damage.
use mod_api::*;
use std::collections::HashMap;
use std::sync::{LazyLock,Mutex};

const TAG:&str="tlm_maid_rocket_v1";
const KIND:&str="minecraft:firework_rocket";
const MAX_FLIGHTS:usize=64;
const MAX_STARS:usize=16;
const MAX_COLORS:usize=16;
const MAX_PACKET:usize=12000;
const MAX_TARGETS:usize=64;
const DAMAGE_RADIUS:f64=5.;
const VIEW_RADIUS:f64=96.;
#[derive(Clone)]
struct Flight {uuid:u128,maid:u32,maid_uuid:u128,owner:u128,end:i64,stars:Vec<FireworkExplosion>}
type Key=(String,u32);
static FLIGHTS:LazyLock<Mutex<HashMap<Key,Flight>>>=LazyLock::new(||Mutex::new(HashMap::new()));
static BURST:Mutex<Option<ToClient<String>>>=Mutex::new(None);
fn flights()->std::sync::MutexGuard<'static,HashMap<Key,Flight>>{FLIGHTS.lock().unwrap_or_else(|e|e.into_inner())}
pub(crate) fn hears()->bool{!flights().is_empty()}
pub(crate) fn reset(){flights().clear();}
fn tagged(h:&dyn ServerHost,e:EntityRef)->bool{e.tags(h).is_some_and(|t|t.iter().any(|s|s==TAG))}
pub(crate) fn join(h:&dyn ServerHost,e:&EntityJoinLevelEvent<'_>)->bool{
 // Only discard our own interrupted saved carriers: their star data is not
 // persisted and their safe native item never has an explosive star.
 e.loaded_from_disk&&e.kind==KIND&&h.entity(e.entity).is_some_and(|v|tagged(h,v))
}
pub(crate) fn leave(e:&EntityLeaveLevelEvent<'_>){
 if e.kind==KIND{flights().remove(&(e.dimension.to_owned(),e.entity));}
}

fn color_list(tag:Option<&Tag>)->Option<Vec<u32>>{
 let ints:Vec<i32>=match tag{
  None=>return Some(vec![]),
  Some(Tag::IntArray(v)) if v.len()<=MAX_COLORS=>v.clone(),
  Some(Tag::List(v)) if v.len()<=MAX_COLORS=>v.iter().map(|t|if let Tag::Int(n)=t{Some(*n)}else{None}).collect::<Option<_>>()?,
  _=>return None,
 };
 ints.into_iter().map(|n|u32::try_from(n).ok().filter(|c|*c<=0xffffff)).collect()
}
fn flag(tag:Option<&Tag>)->Option<bool>{match tag{None=>Some(false),Some(Tag::Byte(n))=>Some(*n!=0),_=>None}}
fn read_fireworks(tag:Option<Tag>)->Option<(u8,Vec<FireworkExplosion>)>{
 let Some(tag)=tag else{return Some((1,vec![]))};
 let Tag::Compound(data)=tag else{return None};
 let duration=match data.get(&"flight_duration".into()){None=>0,Some(Tag::Byte(v))=>*v as u8,Some(Tag::Int(v))=>u8::try_from(*v).ok()?,_=>return None};
 // Survival rockets have up to three gunpowder and seven stars. Reject
 // oversized command-created recipes instead of silently consuming them.
 if duration>3{return None}
 let Some(list)=data.get(&"explosions".into())else{return Some((duration,vec![]))};
 let Tag::List(stars)=list else{return None};if stars.len()>MAX_STARS{return None}
 let mut out=Vec::with_capacity(stars.len());
 for star in stars{
  let Tag::Compound(s)=star else{return None};
  let shape=match s.get(&"shape".into()){Some(Tag::String(v))=>{let name=v.to_string_lossy();FireworkShape::from_name(name.strip_prefix("minecraft:").unwrap_or(&name))},None=>FireworkShape::SmallBall,_=>return None};
  out.push(FireworkExplosion{shape,colors:color_list(s.get(&"colors".into()))?,fade_colors:color_list(s.get(&"fade_colors".into()))?,trail:flag(s.get(&"has_trail".into()))?,twinkle:flag(s.get(&"has_twinkle".into()))?});
 }
 Some((duration,out))
}
fn component()->ComponentId{ComponentId::new("minecraft:fireworks").unwrap()}
fn safe_item(h:&dyn ServerHost,ammo:&ItemStack,duration:u8)->Option<Compound>{
 let mut plain=ItemStack::of(ammo.item());
 let mut contents=Compound::new();contents.insert("flight_duration".into(),Tag::Byte(duration as i8));
 contents.insert("explosions".into(),Tag::List(vec![]));
 let mut patch=Compound::new();patch.insert("minecraft:fireworks".into(),Tag::Compound(contents));
 plain.set_components(patch).ok()?;
 // The exact stack put in the summon NBT is starless, even when the
 // original stack had custom components.
 let (d,stars)=read_fireworks(ItemResource::of(&plain).value(h,&component()))?;
 if d!=duration||!stars.is_empty(){return None}
 plain.to_nbt(h)
}
fn distance(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum::<f64>().sqrt()}
fn lifetime(duration:u8,a:i32,b:i32)->i64{10*(1+i64::from(duration))+i64::from(a+b)}
fn damage(stars:usize,d:f64)->f32{
 if stars==0||!d.is_finite()||!(0.0..DAMAGE_RADIUS).contains(&d){return 0.}
 ((5.+2.*stars as f64)*((DAMAGE_RADIUS-d)/DAMAGE_RADIUS).sqrt())as f32
}
fn uuid_tag(uuid:u128)->Tag{Tag::IntArray(vec![(uuid>>96)as i32,(uuid>>64)as i32,(uuid>>32)as i32,uuid as i32])}
fn launch(h:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,target:EntityRef)->Result<Vec<(Key,Flight)>,()>{
 let living=h.living(maid).ok_or(())?;
 let weapon=living.equipment(h,EquipmentSlot::MainHand).ok_or(())?;
 let ammo=living.equipment(h,EquipmentSlot::OffHand).ok_or(())?;
 if weapon.item().id(h)!="minecraft:crossbow"||ammo.item().id(h)!=KIND{return Err(())}
 let (duration,stars)=read_fireworks(ItemResource::of(&ammo).value(h,&component())).ok_or(())?;
 let safe=safe_item(h,&ammo,duration).ok_or(())?;
 let maid_uuid=maid.uuid(h).ok_or(())?;let owner=super::owner_id(h,maid.id()).ok_or(())?;
 let dim=level.dimension().id(h).ok_or(())?;let now=level.game_time(h).ok_or(())?;
 let a=maid.eye_position(h).ok_or(())?;let b=target.eye_position(h).ok_or(())?;
 let aim=distance(a,b);if !aim.is_finite()||aim<0.01{return Err(())}
 let d=maid.position(h).zip(target.position(h)).map(|(a,b)|distance(a,b)).filter(|v|v.is_finite()).unwrap_or(aim);
 let (speed,spread)=super::range::arrow_ballistics(5,d);
 let delta=std::array::from_fn::<_,3,_>(|i|(b[i]-a[i])/aim);
 let count=super::range::shot_count(5,super::range::enchant(&weapon,"minecraft:multishot"));
 if flights().len().saturating_add(count)>MAX_FLIGHTS{return Err(())}
 if !maid.set_rotation(h,(-delta[0].atan2(delta[2])).to_degrees()as f32,(-delta[1].atan2(delta[0].hypot(delta[2]))).to_degrees()as f32){return Err(())}
 if living.set_equipment(h,EquipmentSlot::OffHand,ammo.shrink(1))!=Ok(true){return Err(())}
 let mut current=Some(weapon);let mut out=Vec::with_capacity(count);
 for _ in 0..count{
  let Some(w)=current.take()else{break};
  let (vel,life)=level.with_random(h,|rng|{
   let vel=delta.map(|v|(v+0.0172275*f64::from(spread)*(rng.next_double()-rng.next_double()))*f64::from(speed));
   let a=rng.next_int_bound(6).unwrap_or(0);let b=rng.next_int_bound(7).unwrap_or(0);
   (vel,lifetime(duration,a,b))
  }).ok_or(())?;
  let mut nbt=Compound::new();
  nbt.insert("FireworksItem".into(),Tag::Compound(safe.clone()));
  nbt.insert("Life".into(),Tag::Int(0));
  // Native expiry is a harmless fallback. Our own tick runs the real
  // constrained explosion at the original lifetime; no native AoE damage.
  nbt.insert("LifeTime".into(),Tag::Int((life+2)as i32));
  nbt.insert("ShotAtAngle".into(),Tag::Byte(1));
  nbt.insert("Owner".into(),uuid_tag(maid_uuid));
  nbt.insert("Motion".into(),Tag::List(vel.into_iter().map(|v|Tag::Double(v.to_bits())).collect()));
  nbt.insert("Tags".into(),Tag::List(vec![Tag::String(TAG.into())]));
  let id=h.summon(&dim,KIND,[a[0],a[1]-0.10,a[2]],nbt).ok_or(())?;
  let e=h.entity(id).ok_or(())?;let uuid=e.uuid(h).ok_or(())?;
  if !h.projectile(e).is_some_and(|p|p.set_owner(h,Some(maid)))||!e.set_velocity(h,vel)||!e.set_saved(h,false)||!tagged(h,e){return Err(())}
  out.push(((dim.clone(),id),Flight{uuid,maid:maid.id(),maid_uuid,owner,end:now.saturating_add(life),stars:stars.clone()}));
  let next=w.hurt_and_break(h,level,3,None).map_err(|_|())?;
  if living.set_equipment(h,EquipmentSlot::MainHand,next.clone())!=Ok(true){return Err(())}
  current=next;
 }
 if out.is_empty(){return Err(())}
 Ok(out)
}
pub(crate) fn fire(h:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,target:EntityRef)->bool{
 let Ok(out)=h.transaction(|h,_|launch(h,level,maid,target))else{return false};
 let live:Vec<_>=out.into_iter().filter(|(k,f)|h.entity(k.1).is_some_and(|e|e.uuid(h)==Some(f.uuid)&&tagged(h,e))).collect();
 let count=live.len();if count==0{return false}
 {let mut all=flights();for (key,flight) in live{all.insert(key,flight);}}
 for i in 0..count{
  let r=(level.game_time(h).unwrap_or(0)as u64).wrapping_mul(6364136223846793005).wrapping_add(u64::from(maid.id())).wrapping_add((i as u64).wrapping_mul(1442695040888963407));
  maid.play_sound(h,"minecraft:item.crossbow.shoot",1.,1./(0.8+((r>>32)%1000)as f32/1000.*0.4));
 }
 true
}

fn valid_pos(v:[f64;3])->bool{v.iter().all(|n|n.is_finite()&&n.abs()<=30_000_000.)}
fn mix_colors(v:&[u32])->String{v.iter().map(u32::to_string).collect::<Vec<_>>().join(",")}
fn parse_colors(s:&str)->Option<Vec<u32>>{
 if s.is_empty(){return Some(vec![])}
 let v:Vec<_>=s.split(',').map(|s|s.parse::<u32>().ok().filter(|n|*n<=0xffffff)).collect::<Option<_>>()?;
 (v.len()<=MAX_COLORS).then_some(v)
}
fn code_vec(v:[f64;3])->String{format!("{},{},{}",v[0],v[1],v[2])}
fn parse_vec(s:&str)->Option<[f64;3]>{
 let v:Vec<_>=s.split(',').map(|n|n.parse::<f64>().ok()).collect::<Option<_>>()?;
 let a:[f64;3]=v.try_into().ok()?;valid_pos(a).then_some(a)
}
fn encode(dim:&str,r:&FireworksRequest)->String{
 let mut s=format!("{}|{}|{}",dim,code_vec(r.at),code_vec(r.velocity));
 for a in &r.explosions{s.push_str(&format!("|{};{};{};{};{}",a.shape.name(),mix_colors(&a.colors),mix_colors(&a.fade_colors),u8::from(a.trail),u8::from(a.twinkle)));}
 s
}
fn decode(s:&str)->Option<(&str,FireworksRequest)>{
 if s.len()>MAX_PACKET{return None}
 let mut parts=s.split('|');let dim=parts.next()?;
 if dim.len()>128||Identifier::parse(dim).is_err(){return None}
 let at=parse_vec(parts.next()?)?;let velocity=parse_vec(parts.next()?)?;
 if velocity.iter().any(|n|n.abs()>12.){return None}
 let mut explosions=Vec::new();
 for row in parts{
  if explosions.len()>=MAX_STARS{return None}
  let mut c=row.split(';');
  let shape=c.next()?;if !matches!(shape,"small_ball"|"large_ball"|"star"|"creeper"|"burst"){return None}
  let colors=parse_colors(c.next()?)?;let fade_colors=parse_colors(c.next()?)?;
  let bit=|s:&str|match s{"1"=>Some(true),"0"=>Some(false),_=>None};
  let trail=bit(c.next()?)?;let twinkle=bit(c.next()?)?;
  if c.next().is_some(){return None}
  explosions.push(FireworkExplosion{shape:FireworkShape::from_name(shape),colors,fade_colors,trail,twinkle});
 }
 Some((dim,FireworksRequest{at,velocity,explosions,audible:true}))
}
fn receive(s:String,ctx:&mut dyn IPayloadContext)->Result<(),String>{
 let Some((dim,r))=decode(&s)else{return Ok(())};
 let Ok(p)=ctx.player()else{return Ok(())};
 let Ok(h)=ctx.client_host()else{return Ok(())};
 if p.level(h).and_then(|l|l.dimension().id(h)).as_deref()==Some(dim){
  let _=h.create_fireworks(&r);
 }
 Ok(())
}
pub(crate) fn register(registrar:&mut dyn Registrar){
 let token=registrar.payload_handlers().registrar("1").optional().play_to_client_typed::<String>(PayloadId("touhou_little_maid:maid_rocket_burst".into()),receive);
 *BURST.lock().unwrap_or_else(|e|e.into_inner())=Some(token);
}
fn visual(h:&mut dyn ServerHost,level:LevelRef,dim:&str,at:[f64;3],velocity:[f64;3],stars:&[FireworkExplosion]){
 let r=FireworksRequest{at,velocity,explosions:stars.to_vec(),audible:true};
 let packet=encode(dim,&r);if packet.len()>MAX_PACKET{return}
 let Some(players)=level.online_players(h)else{return};
 let mut near:Vec<_>=players.into_iter().filter_map(|p|{let d=distance(p.entity().position(h)?,at);(d<=VIEW_RADIUS).then_some((p,d))}).collect();
 near.sort_by(|a,b|a.1.total_cmp(&b.1));
 let token=BURST.lock().unwrap_or_else(|e|e.into_inner()).clone();
 if let Some(token)=token{for (p,_) in near.into_iter().take(32){let _=token.send(h,p,&packet);}}
}
fn live_maid(h:&mut dyn ServerHost,level:LevelRef,f:&Flight)->Option<EntityRef>{
 let maid=h.entity(f.maid)?;
 if maid.uuid(h)!=Some(f.maid_uuid)||maid.level(h)!=Some(level)||maid.kind(h)?.id(h)!=super::MAID||h.living(maid)?.alive(h)!=Some(true)||super::owner_id(h,maid.id())!=Some(f.owner){return None}
 Some(maid)
}
fn hostile(h:&dyn ServerHost,maid:EntityRef,owner:u128,e:EntityRef)->bool{
 if e==maid{return false}
 let Some(k)=e.kind(h)else{return false};let id=k.id(h);
 if matches!(id.as_str(),super::MAID|"minecraft:player"|"mekanism:robit")||!(k.category(h)==Some(MobCategory::Monster)||h.entity_type_is_enemy(&id)||super::hostile(&id)){return false}
 let Some(l)=h.living(e)else{return false};
 if l.alive(h)!=Some(true)||l.is_tamed(h)==Some(true)||l.owner(h).is_some()||e.entities_team_damage_allowed(h,maid)!=Some(true){return false}
 if let Some(p)=h.player(owner){if e.entities_team_damage_allowed(h,p.entity())!=Some(true){return false}}
 true
}
fn visible(h:&dyn ServerHost,level:LevelRef,at:[f64;3],feet:[f64;3],mid:[f64;3])->bool{
 [feet,mid].into_iter().any(|p|level.line_of_sight(h,at,p)==Some(true)||level.clip(h,at,p,ClipBlock::Collider,ClipFluid::None).is_some_and(|c|c.miss))
}
fn detonate(h:&mut dyn ServerHost,level:LevelRef,key:Key,e:EntityRef,at:[f64;3]){
 let Some(f)=flights().remove(&key)else{return};
 if e.uuid(h)!=Some(f.uuid)||e.level(h)!=Some(level)||!tagged(h,e)||!valid_pos(at){return}
 let velocity=e.velocity(h).filter(|v|valid_pos(*v)&&v.iter().all(|n|n.abs()<=12.)).unwrap_or([0.;3]);
 // Remove before damage so duplicate/reentrant callbacks cannot detonate
 // twice. The direct source is the real rocket while its removal is pending.
 visual(h,level,&key.0,at,velocity,&f.stars);
 if !f.stars.is_empty(){if let Some(maid)=live_maid(h,level,&f){
  if let Some(near)=level.entities_in(h,at.map(|v|v-DAMAGE_RADIUS),at.map(|v|v+DAMAGE_RADIUS)){
   let mut victims:Vec<_>=near.into_iter().filter_map(|v|{if !hostile(h,maid,f.owner,v){return None}let pos=v.position(h)?;let d=distance(pos,at);(d<DAMAGE_RADIUS).then_some((v,pos,d))}).collect();
   victims.sort_by(|a,b|a.2.total_cmp(&b.2));
   for (v,pos,d) in victims.into_iter().take(MAX_TARGETS){
    if !hostile(h,maid,f.owner,v){continue}
    let mid=v.bounding_box(h).map(|b|[pos[0],(b[0][1]+b[1][1])*0.5,pos[2]]).unwrap_or(pos);
    // Slightly retreat from an exact block surface toward the incoming
    // side for LOS; the damage distance still uses the true impact.
    let mag=distance([0.;3],velocity);let sight=if mag>0.001{std::array::from_fn(|i|at[i]-0.01*velocity[i]/mag)}else{at};
    if visible(h,level,sight,pos,mid){let _=v.hurt(h,"minecraft:fireworks",damage(f.stars.len(),d),Some(e),Some(maid));}
   }
  }
 }}
 // Safe empty rocket: even a refused discard never yields native damage.
 let _=e.discard(h);
}
pub(crate) fn impact(h:&mut dyn ServerHost,event:&ProjectileImpactEvent<'_>)->Flow{
 if event.kind!=KIND{return Flow::Continue}
 let key=(event.dimension.to_owned(),event.projectile);
 let Some(f)=flights().get(&key).cloned()else{return Flow::Continue};
 let Some(e)=h.entity(event.projectile)else{flights().remove(&key);return Flow::Continue};
 if e.uuid(h)!=Some(f.uuid)||!tagged(h,e){flights().remove(&key);return Flow::Continue}
 if f.stars.is_empty()&&event.entity.is_none(){return Flow::Continue}
 let Some(level)=e.level(h)else{return Flow::Cancel};
 let Some(pos)=e.position(h)else{return Flow::Cancel};
 let at=if valid_pos(event.at)&&distance(event.at,pos)<=5.{event.at}else{pos};
 // A friendly collision may burst visually but cannot hurt that ally.
 detonate(h,level,key,e,at);Flow::Cancel
}
pub(crate) fn tick(h:&mut dyn ServerHost,level:LevelRef){
 if !hears(){return}let Some(dim)=level.dimension().id(h)else{return};
 let Some(now)=level.game_time(h)else{return};
 let due:Vec<_>=flights().iter().filter(|((d,_),v)|d==&dim&&v.end<=now).map(|(k,f)|(k.clone(),f.uuid)).collect();
 for (key,uuid) in due{
  let e=h.entity(key.1).filter(|e|e.uuid(h)==Some(uuid)&&e.level(h)==Some(level)&&tagged(h,*e));
  if let Some((e,at))=e.and_then(|e|e.position(h).map(|at|(e,at))){
   if valid_pos(at)&&level.entity_ticking(h,at.map(|n|n.floor()as i32))==Some(true){detonate(h,level,key,e,at);}
   else{flights().remove(&key);let _=e.discard(h);}
  }
  else{flights().remove(&key);}
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn no_star_no_damage(){assert_eq!(damage(0,0.),0.);assert_eq!(damage(1,0.),7.);assert_eq!(damage(3,0.),11.);assert_eq!(damage(3,5.),0.);assert_eq!(damage(3,f64::NAN),0.);assert!((damage(2,3.75)-4.5).abs()<0.001);}
 #[test]fn original_lifetime(){assert_eq!(lifetime(1,0,0),20);assert_eq!(lifetime(3,5,6),51);}
 #[test]fn exact_star_component_and_bounded_decode(){
  let mut s=Compound::new();s.insert("shape".into(),Tag::String("creeper".into()));s.insert("colors".into(),Tag::IntArray(vec![0x55ff33,0x3300ff]));s.insert("fade_colors".into(),Tag::List(vec![Tag::Int(0xffffff)]));s.insert("has_trail".into(),Tag::Byte(1));s.insert("has_twinkle".into(),Tag::Byte(1));
  let mut data=Compound::new();data.insert("flight_duration".into(),Tag::Byte(3));data.insert("explosions".into(),Tag::List(vec![Tag::Compound(s)]));
  let (d,stars)=read_fireworks(Some(Tag::Compound(data.clone()))).unwrap();assert_eq!(d,3);assert_eq!(read_fireworks(Some(Tag::Compound(Compound::new()))),Some((0,vec![])));assert_eq!(read_fireworks(None),Some((1,vec![])));assert_eq!(stars[0].shape,FireworkShape::Creeper);assert_eq!(stars[0].colors,[0x55ff33,0x3300ff]);assert!(stars[0].trail&&stars[0].twinkle);
  let r=FireworksRequest{at:[1.,2.,3.],velocity:[0.1,0.2,0.3],explosions:stars,audible:true};let packet=encode("minecraft:overworld",&r);assert_eq!(decode(&packet).unwrap(),("minecraft:overworld",r));
  data.insert("flight_duration".into(),Tag::Byte(4));assert!(read_fireworks(Some(Tag::Compound(data))).is_none());
  assert!(decode("minecraft:overworld|1,2,3|9,0,99").is_none());assert!(decode("minecraft:overworld|NaN,2,3|0,0,0").is_none());
  assert!(decode("minecraft:overworld|1,2,3|0,0,0|star;16777216;;1;0").is_none());
 }
}
