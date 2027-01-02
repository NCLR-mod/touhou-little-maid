// Skeletal animation playback of the supplied Taisho Blockbench asset.
use mod_api::*;
use super::maid_joy::{Joy,JoyVisual};
use std::sync::{Arc,Mutex};
use std::sync::atomic::{AtomicU32,Ordering};

static ATTACK_SEQ:AttachmentType<i32>=AttachmentType{
 namespace:"touhou_little_maid",name:"attack_animation",default:||0,copy_on_death:false,sync:true,
 codec:Some(AttachmentCodec{
  encode:|v|Ok([("sequence".into(),Tag::Int(*v))].into()),
  decode:|d|match d.get(&"sequence".into()){Some(Tag::Int(v))=>Ok(*v),_=>Err(AttachmentError::Decode)}
 })
};
// Synced aim pose only; no equipment or ammo is attached to the renderer.
// Value packs ranged mode and a 1..10 phase. Reset on join/leave/interrupt.
static AIM_POSE:AttachmentType<i32>=AttachmentType{
 namespace:"touhou_little_maid",name:"ranged_aim_pose",default:||0,copy_on_death:false,sync:true,
 codec:Some(AttachmentCodec{encode:|v|Ok([("pose".into(),Tag::Int(*v))].into()),decode:|d|match d.get(&"pose".into()){Some(Tag::Int(v))=>Ok(*v),_=>Err(AttachmentError::Decode)}})
};
static AIM:Mutex<Option<std::collections::HashMap<u32,(u8,u8)>>>=Mutex::new(None);
pub fn aim(h:&mut dyn ServerHost,e:EntityRef,mode:u8,phase:u8){
 let val=if matches!(mode,4|5|7)&&phase>0{(i32::from(mode)<<8)|i32::from(phase.min(10))}else{0};let holder=Holder::Entity(e.id());
 if AIM_POSE.get_existing(h,holder).ok().flatten().unwrap_or(0)!=val{let _=AIM_POSE.set(h,holder,val);}
}
fn aim_pose(id:u32)->Option<(u8,u8)>{AIM.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&id).copied())}
// The authoritative meal session sets this only after successful native
// item-use admission. The actual picnic vehicle and edible equipment are
// validated client-side; a stale or unrelated pose is never rendered.
static HOME_USE:AttachmentType<i32>=AttachmentType{
 namespace:"touhou_little_maid",name:"home_meal_use",default:||0,copy_on_death:false,sync:true,
 codec:Some(AttachmentCodec{encode:|v|Ok([("mode".into(),Tag::Int(*v))].into()),decode:|d|match d.get(&"mode".into()){Some(Tag::Int(v)) if (0..=4).contains(v)=>Ok(*v),_=>Err(AttachmentError::Decode)}})
};
pub fn home_food_pose(h:&mut dyn ServerHost,e:EntityRef,mode:i32){
 let mode=mode.clamp(0,4);let holder=Holder::Entity(e.id());
 if HOME_USE.get_existing(h,holder).ok().flatten().unwrap_or(0)!=mode{let _=HOME_USE.set(h,holder,mode);}
}
static HOME_USES:Mutex<Option<std::collections::HashMap<u32,(i32,u32,u128)>>>=Mutex::new(None);
fn home_use(id:u32,partial:f32)->Option<(i32,f32)>{
 let map=HOME_USES.lock().unwrap_or_else(|e|e.into_inner());
 let &(mode,start,_)=map.as_ref()?.get(&id)?;
 let age=CLIENT_TICK.load(Ordering::Relaxed).wrapping_sub(start);
 (age<=200).then_some((mode,(age as f32+partial.clamp(0.,1.))/20.))
}
// A synchronized UUID, not an ID-only visual flag. It is cleared on
// join and task interruption, and never copied on death.
static BEG_POSE:AttachmentType<String>=AttachmentType{
 namespace:"touhou_little_maid",name:"beg_animation",default:String::new,copy_on_death:false,sync:true,
 codec:Some(AttachmentCodec{encode:|v|Ok([("maid".into(),Tag::String(v.as_str().into()))].into()),
 decode:|d|super::maid_items::str_tag(d,"maid").filter(|v|v.is_empty()||v.parse::<u128>().is_ok_and(|n|n!=0)).ok_or(AttachmentError::Decode)})
};
pub fn beg_pose(h:&mut dyn ServerHost,e:EntityRef,on:bool){
 let value=if on{let Some(uuid)=e.uuid(h).filter(|&u|u!=0)else{return};uuid.to_string()}else{String::new()};
 let holder=Holder::Entity(e.id());
 if BEG_POSE.get_existing(h,holder).ok().flatten().unwrap_or_default()!=value{let _=BEG_POSE.set(h,holder,value);}
}
static BEG_VISUAL:Mutex<Option<std::collections::HashMap<u32,(u128,u32)>>>=Mutex::new(None);
fn beg_visual_matches(value:&str,uuid:u128)->bool{uuid!=0&&value.parse::<u128>().ok()==Some(uuid)}
fn beg_time(id:u32,partial:f32)->Option<f32>{
 let map=BEG_VISUAL.lock().unwrap_or_else(|e|e.into_inner());
 let &(_,start)=map.as_ref()?.get(&id)?;
 Some((CLIENT_TICK.load(Ordering::Relaxed).wrapping_sub(start)%10) as f32/20.+partial.clamp(0.,1.)/20.)
}
pub fn clear_beg_client(){BEG_VISUAL.lock().unwrap_or_else(|e|e.into_inner()).take();}
static CLIENT_TICK:AtomicU32=AtomicU32::new(0);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct SwingVisual{uuid:u128,seq:i32,start:Option<u32>}
static ATTACKS:Mutex<Option<std::collections::HashMap<u32,SwingVisual>>>=Mutex::new(None);
pub fn clear_attack_client(){ATTACKS.lock().unwrap_or_else(|e|e.into_inner()).take();}
pub fn attack(host:&mut dyn ServerHost,e:EntityRef){
 // Native starts are authoritative. A rejected duplicate or stale entity
 // must not restart the render animation or alter attack/transaction timing.
 let Some(l)=host.living(e)else{return};
 if !l.swing(host,Hand::Main,true){return}
 let holder=Holder::Entity(e.id());
 let seq=ATTACK_SEQ.get_existing(host,holder).ok().flatten().unwrap_or(0).wrapping_add(1);
 let _=ATTACK_SEQ.set(host,holder,if seq==0{1}else{seq});
}
fn observe_swing(old:Option<SwingVisual>,uuid:u128,seq:i32,tick:u32)->SwingVisual{
 let start=match old.filter(|v|v.uuid==uuid){
  Some(v) if v.seq==seq=>v.start,
  Some(_) if seq!=0=>Some(tick),
  _=>None, // baseline on first observation/reused id; no replay on join.
 };
 SwingVisual{uuid,seq,start}
}
fn elapsed(v:SwingVisual,tick:u32,partial:f32)->Option<f32>{
 let t=tick.wrapping_sub(v.start?) as f32+if partial.is_finite(){partial.clamp(0.,1.)}else{0.};
 (t<9.).then_some(t)
}
fn attack_elapsed(id:u32,partial:f32)->Option<f32>{
 let tick=CLIENT_TICK.load(Ordering::Relaxed);
 let map=ATTACKS.lock().unwrap_or_else(|e|e.into_inner());
 elapsed(*map.as_ref()?.get(&id)?,tick,partial)
}
fn fishing_swing_weight(t:Option<f32>)->f32{
 let Some(t)=t else{return 0.};
 if t<2.{smooth(t/2.)}else if t<5.{1.-0.45*smooth((t-2.)/3.)}
 else if t<9.{0.55*(1.-smooth((t-5.)/4.))}else{0.}
}


struct Bone { name:&'static str, offset:[f32;3], base:[f32;3],mesh:i32,end:usize }
struct Key { t:f32,pre:[f32;3],post:[f32;3],interp:u8 }
struct Track { bone:usize,channel:u8,keys:&'static [Key] }
struct Clip { length:f32,looping:bool,tracks:&'static [Track] }
// Only the original computer clip needs Molang math.sin expressions.
struct SineTrack {bone:usize,axis:usize,phase:f32,rate:f32,amplitude:f32}
#[path="joy_anim_data.rs"] mod joy_data;
#[path="home_meal_anim_data.rs"] mod home_meal_data;
#[path="beg_anim_data.rs"] mod beg_data;
#[path="gomoku_anim_data.rs"] mod gomoku_data;
#[path="swing_anim_data.rs"] mod swing_data;
#[path="swim_stand_anim_data.rs"] mod swim_stand_data;
#[path="ride_anim_data.rs"] mod ride_data;
#[path="jump_anim_data.rs"] mod jump_data;
// Authoritative native server on-ground state. UUID payload prevents stale
// entity IDs from selecting a jump. No motion heuristic can activate it.
static AIRBORNE:AttachmentType<String>=AttachmentType{
 namespace:"touhou_little_maid",name:"airborne_animation",default:String::new,copy_on_death:false,sync:true,
 codec:Some(AttachmentCodec{encode:|v|Ok([("maid".into(),Tag::String(v.as_str().into()))].into()),
 decode:|d|super::maid_items::str_tag(d,"maid").filter(|v|v.is_empty()||v.parse::<u128>().is_ok_and(|n|n!=0)).ok_or(AttachmentError::Decode)})
};
fn airborne_value(uuid:Option<u128>,ground:Option<bool>,alive:bool)->String{
 if ground==Some(false)&&alive{uuid.filter(|&u|u!=0).map(|u|u.to_string()).unwrap_or_default()}else{String::new()}
}
pub fn sync_airborne(h:&mut dyn ServerHost,e:EntityRef){
 if h.entity(e.id())!=Some(e){return}
 let alive=h.living(e).and_then(|l|l.alive(h))==Some(true);
 let v=airborne_value(e.uuid(h),e.on_ground(h),alive);
 let holder=Holder::Entity(e.id());
 if AIRBORNE.get_existing(h,holder).ok().flatten().unwrap_or_default()!=v{let _=AIRBORNE.set(h,holder,v);}
}
static JUMPS:Mutex<Option<std::collections::HashMap<u32,(u128,u32)>>>=Mutex::new(None);
pub fn clear_jump_client(){JUMPS.lock().unwrap_or_else(|e|e.into_inner()).take();}
fn jump_time(id:u32,partial:f32)->Option<f32>{
 let m=JUMPS.lock().unwrap_or_else(|e|e.into_inner());
 let &(_,start)=m.as_ref()?.get(&id)?;
 let age=CLIENT_TICK.load(Ordering::Relaxed).wrapping_sub(start)%15;
 Some((age as f32+if partial.is_finite(){partial.clamp(0.,1.)}else{0.})/20.)
}
fn jump_allowed(pose:Pose,in_water:bool,air:Option<f32>)->Option<f32>{
 if in_water||matches!(pose,Pose::Dying|Pose::Sleeping|Pose::Swimming|Pose::Sitting){None}else{air}
}
fn jump_frame(time:f32,ground_speed:f32,vertical_speed:f32,main:bool,off:bool)->Frame{
 use jump_data::*;
 let mut frame=evaluate_clip(&JUMP,time);
 let g=if ground_speed.is_finite(){ground_speed.max(0.)}else{0.};
 let v=if vertical_speed.is_finite(){vertical_speed}else{0.};
 // Source sign(v)*(1-exp(-0.1*abs(v)))*30 with explicit limit at zero.
 let a=v.signum()*(1.-(-0.1*v.abs()).exp())*30.;
 frame[LEFTARM].rot=[if off{30.}else{0.},0.,20.-a];
 frame[RIGHTARM].rot=[if main{30.}else{0.},0.,a-20.];
 frame[LEFTFOREARM].rot[0]=-a+if off{-50.}else{-80.};
 frame[RIGHTFOREARM].rot[0]=-a+if main{-50.}else{-80.};
 frame[DOWNBODY].rot[0]=-(g*4.).clamp(0.,40.);
 frame[ALLBODY].rot[0]=(g*3.).clamp(0.,30.);
 frame[CLOTHE].rot[0]=-7.5-(g*3.).clamp(0.,30.);
 frame
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Ride{Boat,Chair}
static RIDE:Mutex<Option<std::collections::HashMap<u32,Ride>>>=Mutex::new(None);
pub fn clear_ride_client(){RIDE.lock().unwrap_or_else(|e|e.into_inner()).take();}
fn ride_visual(id:u32)->Option<Ride>{RIDE.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&id).copied())}
fn ride_kind(passenger:Option<bool>,kind:Option<&str>)->Option<Ride>{
    if passenger!=Some(true){return None}
    let kind=kind?;
    let boat=kind.strip_prefix("minecraft:").is_some_and(|name|name=="boat"||name.ends_with("_boat")||name=="bamboo_raft"||name=="bamboo_chest_raft");
    Some(if boat{Ride::Boat}else{Ride::Chair})
}
fn actual_ride(host:&dyn ClientHost,e:EntityRef)->Option<Ride>{
    let passenger=e.is_passenger(host);
    if passenger!=Some(true){return None}
    let vehicle=e.vehicle(host)?;
    let level=e.level(host)?;
    if vehicle==e||vehicle.level(host)!=Some(level)||host.entity(vehicle.id())!=Some(vehicle){return None}
    let kind=vehicle.kind(host)?.id(host);
    ride_kind(passenger,Some(&kind))
}
fn native_render_pose(pose:Pose,wait:bool,fishing:bool,joy:bool,ride:Option<Ride>)->Pose{
    // Original death/sleep/visual swimming are highest priority, followed
    // by actual ride, joy and sitting. No pose is inferred from movement.
    if matches!(pose,Pose::Dying|Pose::Sleeping|Pose::Swimming){pose}
    else if wait||fishing||joy||ride.is_some(){Pose::Sitting}else{pose}
}
fn ride_frame(kind:Ride,time:f32)->Frame{
    match kind{
        Ride::Boat=>evaluate_clip(&ride_data::BOAT,time),
        Ride::Chair=>{
            let mut frame=evaluate_clip(&ride_data::CHAIR,time);
            let t=if time.is_finite(){time.rem_euclid(ride_data::CHAIR.length)}else{0.};
            for s in ride_data::CHAIR_SINES{frame[s.bone].rot[s.axis]+=(s.phase+t*s.rate).to_radians().sin()*s.amplitude;}
            frame
        }
    }
}
static JOY:Mutex<Option<std::collections::HashMap<u32,JoyVisual>>>=Mutex::new(None);
fn joy_visual(id:u32)->Option<JoyVisual>{JOY.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&id).copied())}

#[path="anim_data.rs"] mod data;
use data::{BONES,CLIPS,MODEL_NAMES};
const N:usize=BONES.len();
const IDLE:usize=0; const WALK:usize=1; const RUN:usize=2; const HURT:usize=3; const DEATH:usize=4; const SIT:usize=5; const SLEEP:usize=6; const SNEAK:usize=7; const SWIM:usize=8;
#[derive(Clone,Copy)]
struct Joint { pos:[f32;3],rot:[f32;3],scale:[f32;3] }
const IDENTITY:Joint=Joint{pos:[0.;3],rot:[0.;3],scale:[1.;3]};
type Frame=[Joint;N];
static MODELS:Mutex<Option<Arc<Vec<ModelRef>>>>=Mutex::new(None);
struct History { age:f32,red:bool,hurt:f32,pose:Pose,joy:Option<JoyVisual>,ride:Option<Ride>,pose_start:f32,frame:Frame }
static HISTORY:Mutex<Option<Vec<(u32,History)>>>=Mutex::new(None);
pub fn names()->impl Iterator<Item=String> {MODEL_NAMES.iter().map(|n|format!("touhou_little_maid:maid/{n}"))}
pub fn refresh(host:&dyn ClientHost) {
    let handles:Option<Vec<_>>=names().map(|n|host.render_assets().model(&Identifier::parse_namespaced(&n)?).ok()).collect();
    *MODELS.lock().unwrap_or_else(|e|e.into_inner())=handles.map(Arc::new);
    HISTORY.lock().unwrap_or_else(|e|e.into_inner()).take();
    JOY.lock().unwrap_or_else(|e|e.into_inner()).take();
    HOME_USES.lock().unwrap_or_else(|e|e.into_inner()).take();
    clear_beg_client();
    clear_attack_client();
    clear_ride_client();
    clear_jump_client();
}
pub fn ready()->bool{ MODELS.lock().unwrap_or_else(|e|e.into_inner()).is_some() }
pub fn prune(seen:&std::collections::HashSet<u32>) {
    if let Some(history)=HISTORY.lock().unwrap_or_else(|e|e.into_inner()).as_mut() {history.retain(|(id,_)|seen.contains(id));}
}
fn sample(keys:&[Key],t:f32)->[f32;3] {
    if t<keys[0].t{return keys[0].pre;}
    let next=keys.partition_point(|k|k.t<=t);
    if next==keys.len(){return keys[next-1].post;}
    let a=&keys[next-1]; let b=&keys[next];
    let p=((t-a.t)/(b.t-a.t).max(0.000001)).clamp(0.,1.);
    if a.interp==2{return a.post;}
    if b.interp==1 || a.interp==1 {
        let p0=if next>1{keys[next-2].post}else{a.post};
        let p3=if next+1<keys.len(){keys[next+1].pre}else{b.pre};
        return std::array::from_fn(|i|{
            let (x,y,z,w)=(p0[i],a.post[i],b.pre[i],p3[i]);
            0.5*((2.*y)+(-x+z)*p+(2.*x-5.*y+4.*z-w)*p*p+(-x+3.*y-3.*z+w)*p*p*p)
        });
    }
    std::array::from_fn(|i|a.post[i]+(b.pre[i]-a.post[i])*p)
}
fn evaluate(index:usize,time:f32)->Frame { evaluate_clip(&CLIPS[index],time) }
fn evaluate_clip(clip:&Clip,time:f32)->Frame {
    let t=if clip.length<=0.{0.}else if clip.looping{time.rem_euclid(clip.length)}else{time.clamp(0.,clip.length)};
    let mut pose=[IDENTITY;N];
    for track in clip.tracks {
        let x=sample(track.keys,t);
        let b=&mut pose[track.bone];
        match track.channel {0=>b.pos=x,1=>b.rot=x,2=>b.scale=x,_=>{}}
    }
    pose
}
fn joy_frame(kind:Joy,time:f32)->Frame{
    if kind==Joy::Picnic{return evaluate_clip(&home_meal_data::PICNIC,time);}
    if kind==Joy::Gomoku{return evaluate_clip(&gomoku_data::GOMOKU,time);}
    let (clip,sines)=match kind{
        Joy::Bookshelf=>(&joy_data::BOOKSHELF,joy_data::BOOKSHELF_SINES),
        Joy::Computer=>(&joy_data::COMPUTER,joy_data::COMPUTER_SINES),
        Joy::Keyboard=>(&joy_data::KEYBOARD,joy_data::KEYBOARD_SINES),
        Joy::Gomoku|Joy::Picnic=>unreachable!(),
    };
    let mut frame=evaluate_clip(clip,time);
    let t=time.rem_euclid(clip.length);
    for s in sines{frame[s.bone].rot[s.axis]+=(s.phase+t*s.rate).to_radians().sin()*s.amplitude;}
    frame
}
fn layer_home_use(frame:&mut Frame,mode:i32,time:f32){
    let clip=match mode{1=>&home_meal_data::USE_MAINHAND_EAT,2=>&home_meal_data::USE_OFFHAND_EAT,3=>&home_meal_data::USE_MAINHAND_DRINK,4=>&home_meal_data::USE_OFFHAND_DRINK,_=>return};
    let layer=evaluate_clip(clip,time);
    // Replace only the authored channels; the seated lower body and
    // inactive hand keep their original picnic transforms.
    for track in clip.tracks{
        let i=track.bone;
        match track.channel{0=>frame[i].pos=layer[i].pos,1=>frame[i].rot=layer[i].rot,2=>frame[i].scale=layer[i].scale,_=>{}}
    }
}
fn layer_game_result(frame:&mut Frame,result:u8){
    let clip=match result{1=>&gomoku_data::GAME_WIN,2=>&gomoku_data::GAME_LOST,_=>return};
    let layer=evaluate_clip(clip,0.);
    for track in clip.tracks{
        let i=track.bone;
        match track.channel{0=>frame[i].pos=layer[i].pos,1=>frame[i].rot=layer[i].rot,2=>frame[i].scale=layer[i].scale,_=>{}}
    }
}
fn layer_beg(frame:&mut Frame,time:f32){
    let layer=evaluate_clip(&beg_data::BEG,time);
    // The misc clip owns only its authored rotation tracks. Locomotion,
    // root position and AllHead native target look stay independent.
    for track in beg_data::BEG.tracks{frame[track.bone].rot=layer[track.bone].rot;}
}
// The original swing controller is a separate one-shot layer. Apply its
// authored joint offsets after locomotion smoothing so the 0.375 s clip
// is not flattened into the former generic nine-tick arm wave.
fn layer_swing(frame:&mut Frame,time:f32){
    if !time.is_finite()||!(0.0..swing_data::SWING.length).contains(&time){return}
    let layer=evaluate_clip(&swing_data::SWING,time);
    for track in swing_data::SWING.tracks{
       let i=track.bone;for k in 0..3{frame[i].rot[k]+=layer[i].rot[k];}
    }
}
fn mix(a:&mut Frame,b:&Frame,w:f32) {
    let w=w.clamp(0.,1.);
    for (a,b) in a.iter_mut().zip(b) {
        for i in 0..3{
            a.pos[i]+=(b.pos[i]-a.pos[i])*w;
            a.rot[i]+=(b.rot[i]-a.rot[i])*w;
            a.scale[i]+=(b.scale[i]-a.scale[i])*w;
        }
    }
}
fn smooth(t:f32)->f32 {let t=t.clamp(0.,1.);t*t*(3.-2.*t)}
// Actual native swimming pose and water contact are distinct in the upstream
// AnimationRegister. In-water standing must not replay the horizontal crawl.
fn water_clip(pose:Pose,in_water:bool)->Option<bool>{
    if pose==Pose::Swimming{Some(false)}
    else if in_water&&!matches!(pose,Pose::Dying|Pose::Sleeping|Pose::Sitting){Some(true)}
    else{None}
}
fn swim_stand_frame(time:f32,ground_speed:f32,head_yaw:f32)->Frame{
    let mut frame=evaluate_clip(&swim_stand_data::SWIM_STAND,time);
    // Exact supported Molang expressions; ground_speed is measured horizontal
    // blocks/sec from client positions, head_yaw is the native relative head angle.
    let g=if ground_speed.is_finite(){ground_speed.max(0.)}else{0.};
    let y=if head_yaw.is_finite(){head_yaw.clamp(-180.,180.)}else{0.};
    let pitch=(50.*g).sqrt().min(30.);
    // Rotation conversion [x,-y,-z] matches the original rig importer.
    frame[swim_stand_data::ALL_BODY].rot=[pitch,0.5*y,-0.15*y];
    frame[swim_stand_data::M_HEAD].rot=[-pitch,-0.5*y,0.];
    frame
}
fn compute(e:&EntityRenderState,wait:bool,clock:f32,motion:Option<(f32,f32)>,gear:&[Option<ItemStack>;6])->Frame {
    let l=e.living;
    // The client's animation clock advances even for custom entities whose age is not replicated.
    let age=clock;
    let native_speed=l.map_or(0.,|s|s.walk_animation_speed).clamp(0.,1.);
    let (speed,phase)=motion.map_or((native_speed,l.map_or(0.,|s|s.walk_animation_pos)*0.67/std::f32::consts::TAU),
        |(speed,phase)|(speed.max(native_speed),phase));
    let joy=joy_visual(e.id);
    let fishing=joy.is_none()&&super::fishing::visual(e.id);
    let native_pose=l.map_or(Pose::Standing,|s|s.pose);
    let ride=ride_visual(e.id);
    let pose=native_render_pose(native_pose,wait,fishing,joy.is_some(),ride);
    let jump=jump_allowed(pose,l.is_some_and(|s|s.is_in_water),jump_time(e.id,e.partial));
    let red=l.is_some_and(|v|v.has_red_overlay);
    let mut map=HISTORY.lock().unwrap_or_else(|e|e.into_inner());
    let h=map.get_or_insert_with(Vec::new);
    let idx=h.iter().position(|(id,_)|*id==e.id);
    let prev=idx.map(|i|&h[i].1).filter(|x|age>=x.age && age-x.age<20.);
    let pose_start=prev.filter(|x|x.pose==pose&&x.joy==joy&&x.ride==ride).map_or(age,|x|x.pose_start);
    let hurt=if red && prev.is_none_or(|x|!x.red){age}else{prev.map_or(-100.,|x|x.hurt)};
    let idle_time=age/20.+(e.id%17) as f32*1.21;
    let mut frame=evaluate(IDLE,idle_time);
    let death=l.map_or(0.,|s|s.death_time);
    let swing_elapsed=attack_elapsed(e.id,e.partial);
    let swing_time=swing_elapsed.map(|t|t/20.).filter(|&t|t<swing_data::SWING.length);
    let swing_layer=death<=0.&&!matches!(pose,Pose::Sleeping|Pose::Dying)&&!wait&&!fishing&&joy.is_none()&&aim_pose(e.id).is_none();
    if death>0. || pose==Pose::Dying {frame=evaluate(DEATH,death/20.);}
    else if pose==Pose::Sitting {
        if let Some(v)=joy{frame=joy_frame(v.kind,(age-pose_start)/20.);if v.kind==Joy::Gomoku{layer_game_result(&mut frame,v.game);}}
        else if let Some(kind)=ride.filter(|_|!fishing){frame=ride_frame(kind,(age-pose_start)/20.);}
        else{frame=evaluate(SIT,0.);frame[0].pos[1]-=0.45881516;}
    }
    else if pose==Pose::Sleeping {frame=evaluate(SLEEP,(age-pose_start)/20.);}
    else if let Some(standing)=water_clip(pose,l.is_some_and(|s|s.is_in_water)) {
        frame=if standing{swim_stand_frame(age/20.,ground_speed(e.id,e.partial),l.map_or(0.,|s|s.y_rot))}
        else{evaluate(SWIM,age/20.)};
    }
    else if let Some(t)=jump {frame=jump_frame(t,ground_speed(e.id,e.partial),vertical_speed(e.id,e.partial),gear[4].as_ref().is_some_and(|s|s.count()>0),gear[5].as_ref().is_some_and(|s|s.count()>0));}
    else if pose==Pose::Crouching {frame=evaluate(SNEAK,age/20.);}
    else {
        let mut walk=evaluate(WALK,phase*CLIPS[WALK].length);
        mix(&mut walk,&evaluate(RUN,phase*CLIPS[RUN].length),smooth((speed-0.65)/0.30));
        mix(&mut frame,&walk,smooth(speed/0.60));
    }
    if death<=0.&&pose==Pose::Sitting&&joy.is_some_and(|v|v.kind==Joy::Picnic){
        if let Some((mode,t))=home_use(e.id,e.partial){layer_home_use(&mut frame,mode,t);}
    }
    if death<=0.&&pose==Pose::Standing&&jump.is_none()&&!l.is_some_and(|s|s.is_in_water)&&aim_pose(e.id).is_none()&&swing_time.is_none() {
        if let Some(t)=beg_time(e.id,e.partial){layer_beg(&mut frame,t);}
    }
    let hurt_time=(age-hurt)/20.;
    if death<=0. && pose!=Pose::Sitting && pose!=Pose::Sleeping && (0.0..0.5).contains(&hurt_time) {
        // The original one-shot hurt animation is layered and fades back to the locomotion pose.
        let w=smooth(hurt_time/0.05)*smooth((0.5-hurt_time)/0.1);
        let hurt_pose=evaluate(HURT,hurt_time);
        for track in CLIPS[HURT].tracks {
            let i=track.bone;
            let (a,b)=match track.channel {0=>(&mut frame[i].pos,hurt_pose[i].pos),1=>(&mut frame[i].rot,hurt_pose[i].rot),_=>(&mut frame[i].scale,hurt_pose[i].scale)};
            for k in 0..3{a[k]+=(b[k]-a[k])*w;}
        }
    }
    if pose!=Pose::Sleeping && death<=0. {
        let aimed=if !wait&&!fishing&&joy.is_none(){aim_pose(e.id)}else{None};
        let swing=fishing_swing_weight(swing_elapsed);
        // Native bobber is cast by this maid. Preserve the original seated
        // lower body and layer a compatible one-handed rod-holding pose.
        if fishing{
            for(i,b)in BONES.iter().enumerate(){
                let dst=match b.name{
                    "RightArm"=>Some([-35.-45.*swing, -12., 0.]),
                    "RightForeArm"=>Some([-18.-12.*swing,0.,0.]),
                    _=>None,
                };
                if let Some(dst)=dst{for k in 0..3{frame[i].rot[k]=dst[k]-b.base[k];}}
            }
        }
        let pitch=l.map_or(e.pitch,|s|s.x_rot);
        let yaw=l.map_or(0.,|s|s.y_rot);
        if let Some((mode,phase))=aimed {
            let progress=(phase.min(9)as f32/9.).clamp(0.,1.);let w=0.65+0.35*progress;
            let cross=mode==5;let recoil=if phase==10{8.}else{0.};
            // Vanilla arm-posing convention adapted to Taisho's Arm/ForeArm
            // hierarchy, smoothly layered over the original locomotion clips.
            for(i,b)in BONES.iter().enumerate(){
                let dst=if mode==7 {
                    // One-handed raised trident, pull back while charging,
                    // then a short forward throw; left arm follows locomotion.
                    match b.name {
                        "RightArm"=>Some([if phase==10{-102.+pitch.clamp(-45.,45.)}else{-92.-37.*progress+pitch.clamp(-45.,45.)},-12.+25.*progress,0.]),
                        "RightForeArm"=>Some([if phase==10{-5.}else{-40.*progress},0.,0.]),
                        "UpperBody"=>Some([0.,if phase==10{-8.}else{15.*progress},0.]),
                        _=>None,
                    }
                }else{match b.name{
                    "RightArm"=>Some([(if cross{-76.}else{-90.})+pitch.clamp(-45.,45.)+recoil,(if cross{-30.}else{-12.})-yaw.clamp(-50.,50.)*0.3,0.]),
                    "LeftArm"=>Some([(if cross{-65.}else{-86.})+pitch.clamp(-45.,45.),(if cross{36.}else{32.})-yaw.clamp(-50.,50.)*0.3,0.]),
                    "RightForeArm"=>Some([(if cross{-24.}else{-8.})-14.*progress,0.,0.]),
                    "LeftForeArm"=>Some([(if cross{-35.}else{-15.})-26.*progress,0.,0.]),
                    _=>None,
                }};if let Some(dst)=dst{for k in 0..3{frame[i].rot[k]+=(dst[k]-b.base[k]-frame[i].rot[k])*w;}}
            }
        }
        for (i,b) in BONES.iter().enumerate(){
            if b.name=="AllHead" && joy.is_none() {frame[i].rot[0]+=pitch.clamp(-50.,50.);frame[i].rot[1]-=yaw.clamp(-80.,80.);}
            // The source model's eyes are independent, allowing the original-scale face to blink.
            if b.name=="LeftEyelid" || b.name=="RightEyelid" {
                let blink=(age+(e.id%13) as f32).rem_euclid(65.);
                let amount=if blink>60.{((blink-62.5).abs()/2.5).max(0.12)}else{1.};
                frame[i].scale[1]*=amount;
            }
        }
    }
    if let Some(prev)=prev {
        // 0.10 s critically smooth interpolation across changing native poses.
        let dt=(age-prev.age).max(0.);
        if dt>0. {let mut old=prev.frame;mix(&mut old,&frame,1.-(-dt/1.5).exp());frame=old;}
    }
    let history=History{age,red,hurt,pose,joy,ride,pose_start,frame};
    if let Some(i)=idx {h[i].1=history;} else {if h.len()>=256{h.swap_remove(0);}h.push((e.id,history));}
    if swing_layer{if let Some(t)=swing_time{layer_swing(&mut frame,t);}}
    frame
}
fn render_node(i:usize,frame:&Frame,models:&[ModelRef],gear:&[Option<ItemStack>;6],id:u32,pack:Option<ModelRef>,back:Option<&(u8,ItemStack)>,draw:&mut dyn BlockEntityDrawContext)->Result<(),ModelError>{
    let b=&BONES[i];let j=frame[i];
    if j.scale.iter().any(|x|x.abs()<0.00001){return Ok(());}
    draw.push();
    let offset=std::array::from_fn(|x|b.offset[x]+j.pos[x]);
    if offset!=[0.;3]{draw.translate(offset);}
    let angle:[f32;3]=std::array::from_fn(|x|b.base[x]+j.rot[x]);
    for (axis,dir) in [(2,[0.,0.,1.]),(1,[0.,1.,0.]),(0,[1.,0.,0.])]{
        if angle[axis].abs()>0.00001{draw.rotate_about(dir,angle[axis],[0.;3]);}
    }
    if j.scale!=[1.;3]{draw.scale(j.scale);}
    let mut result=if b.mesh>=0{draw.model(models[b.mesh as usize],0xFFFFFFFF)}else{Ok(())};
    if result.is_ok() {
        armor(b.name,id,draw);
        if b.name=="UpperBody"{if let Some(model)=pack{super::maid_backpack_render::draw(model,draw);}if let Some(stack)=back{super::maid_backpack_render::draw_back(stack,draw);}}
        let held=match b.name {
            "RightHand"=>gear[4].as_ref().map(|s|(s,ItemDisplayContext::ThirdPersonRightHand)),
            "LeftHand"=>gear[5].as_ref().map(|s|(s,ItemDisplayContext::ThirdPersonLeftHand)),
            
            _=>None
        };
        if let Some((stack,context))=held {
            draw.push();
            if b.name=="AllHead" {
                draw.translate([0.,0.20,0.]);draw.scale([0.625;3]);
            } else {
                draw.translate([0.,-0.04,0.]);draw.rotate_about([1.,0.,0.],90.,[0.;3]);
            }
            let _=draw.item(stack,context,None,0);
            draw.pop();
        }
    }
    let mut child=i+1;
    while child<b.end && result.is_ok(){result=render_node(child,frame,models,gear,id,pack,back,draw);child=BONES[child].end;}
    draw.pop();result
}
pub fn render(e:&EntityRenderState,wait:bool,draw:&mut dyn BlockEntityDrawContext)->Option<Result<(),ModelError>> {
    let handles=MODELS.lock().unwrap_or_else(|e|e.into_inner()).clone()?;
    let clock=draw.animation_time() as f32;
    let motion=motion(e.id,e.partial);
    let gear=GEAR.lock().unwrap_or_else(|e|e.into_inner()).as_ref()
        .and_then(|g|g.get(&e.id)).cloned().unwrap_or_else(||std::array::from_fn(|_|None));
    let pose=compute(e,wait,clock,motion,&gear);
    let body=e.living.map_or(e.yaw,|s|s.body_rot);
    draw.translate([0.,0.001,0.]);
    draw.rotate_about([0.,1.,0.],-body,[0.;3]);
    Some(render_node(0,&pose,&handles,&gear,e.id,super::maid_backpack_render::model(e),super::maid_backpack_render::back_item(e).as_ref(),draw))
}
// NCLR stock standard library link.

// Position sampling supplies locomotion when a custom entity has no vanilla limb animation.
struct Motion {pos:[f64;3],phase:f32,previous_phase:f32,speed:f32,previous_speed:f32,ground:f32,previous_ground:f32,vertical:f32,previous_vertical:f32}
static MOTION:Mutex<Option<std::collections::HashMap<u32,Motion>>>=Mutex::new(None);
static GEAR:Mutex<Option<std::collections::HashMap<u32,[Option<ItemStack>;6]>>>=Mutex::new(None);
pub(super) fn motion(id:u32,partial:f32)->Option<(f32,f32)> {
    let m=MOTION.lock().unwrap_or_else(|e|e.into_inner());
    let v=m.as_ref()?.get(&id)?;
    let a=partial.clamp(0.,1.);
    Some((v.previous_speed+(v.speed-v.previous_speed)*a,v.previous_phase+(v.phase-v.previous_phase)*a))
}
fn measured_ground_speed(distance:f32)->f32{
    if distance.is_finite()&&(0.0..=2.0).contains(&distance){distance*20.}else{0.}
}
fn ground_speed(id:u32,partial:f32)->f32{
    let m=MOTION.lock().unwrap_or_else(|e|e.into_inner());
    let Some(v)=m.as_ref().and_then(|m|m.get(&id))else{return 0.};
    let a=if partial.is_finite(){partial.clamp(0.,1.)}else{0.};
    v.previous_ground+(v.ground-v.previous_ground)*a
}
fn vertical_delta(d:f64)->f32{if d.is_finite()&&d.abs()<=2.{(d*20.) as f32}else{0.}}
fn vertical_speed(id:u32,partial:f32)->f32{
 let m=MOTION.lock().unwrap_or_else(|e|e.into_inner());
 let Some(v)=m.as_ref().and_then(|m|m.get(&id))else{return 0.};
 let a=if partial.is_finite(){partial.clamp(0.,1.)}else{0.};
 v.previous_vertical+(v.vertical-v.previous_vertical)*a
}
pub fn client_tick(host:&mut dyn ClientHost,seen:&std::collections::HashSet<u32>) {
    let tick=CLIENT_TICK.fetch_add(1,Ordering::Relaxed).wrapping_add(1);
    {
      let mut visual=JUMPS.lock().unwrap_or_else(|e|e.into_inner());
      let visual=visual.get_or_insert_with(std::collections::HashMap::new);
      visual.retain(|id,_|seen.contains(id));
      for &id in seen{
        let current=(||{
          let e=host.entity(id)?;
          let uuid=e.known_uuid(host)?;
          let v=AIRBORNE.get_existing(host,Holder::Entity(id)).ok().flatten()?;
          beg_visual_matches(&v,uuid).then_some(uuid)
        })();
        if let Some(uuid)=current{
          if visual.get(&id).is_none_or(|(old,_)|*old!=uuid){visual.insert(id,(uuid,tick));}
        }else{visual.remove(&id);}
      }
    }
    {
    let mut attacks=ATTACKS.lock().unwrap_or_else(|e|e.into_inner());
    let attacks=attacks.get_or_insert_with(std::collections::HashMap::new);
    attacks.retain(|id,_|seen.contains(id));
    for &id in seen {
        let current=(||{
            let entity=host.entity(id)?;
            let uuid=entity.known_uuid(host).filter(|&u|u!=0)?;
            let seq=ATTACK_SEQ.get_existing(host,Holder::Entity(id)).ok()?.unwrap_or(0);
            Some((uuid,seq))
        })();
        if let Some((uuid,seq))=current{
            attacks.insert(id,observe_swing(attacks.get(&id).copied(),uuid,seq,tick));
        }else{attacks.remove(&id);}
    }
    }
    {let mut aim=AIM.lock().unwrap_or_else(|e|e.into_inner());let aim=aim.get_or_insert_with(std::collections::HashMap::new);aim.retain(|id,_|seen.contains(id));for &id in seen{let v=AIM_POSE.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or(0);let (mode,phase)=((v>>8)as u8,v as u8);if matches!(mode,4|5|7)&&(1..=10).contains(&phase){aim.insert(id,(mode,phase));}else{aim.remove(&id);}}}
    {
      let mut visual=BEG_VISUAL.lock().unwrap_or_else(|e|e.into_inner());
      let visual=visual.get_or_insert_with(std::collections::HashMap::new);
      visual.retain(|id,_|seen.contains(id));
      for &id in seen{
        let selected=(||{
          let e=host.entity(id)?;
          let uuid=e.known_uuid(host)?;
          if e.is_passenger(host)!=Some(false){return None}
          let v=BEG_POSE.get_existing(host,Holder::Entity(id)).ok().flatten()?;
          beg_visual_matches(&v,uuid).then_some(uuid)
        })();
        if let Some(uuid)=selected{
          if visual.get(&id).is_none_or(|(old,_)|*old!=uuid){visual.insert(id,(uuid,tick));}
        }else{visual.remove(&id);}
      }
    }
    // Resolve the *actual native vehicle* on the client each tick. A stale
    // attachment on the maid, another vehicle, or missing seat cannot choose a Joy pose.
    let joys=seen.iter().filter_map(|&id|host.entity(id).and_then(|e|super::maid_joy::visual(host,e)).map(|v|(id,v))).collect();
    *JOY.lock().unwrap_or_else(|e|e.into_inner())=Some(joys);
    // Rebuilt only for visible maids each client tick from the native
    // SetPassengers graph. No saved synthetic ride flags or per-frame host calls.
    let rides=seen.iter().filter_map(|&id|host.entity(id).and_then(|e|actual_ride(host,e)).map(|ride|(id,ride))).collect();
    *RIDE.lock().unwrap_or_else(|e|e.into_inner())=Some(rides);
    let mut use_guard=HOME_USES.lock().unwrap_or_else(|e|e.into_inner());let uses=use_guard.get_or_insert_with(std::collections::HashMap::new);
    uses.retain(|id,_|seen.contains(id));
    for &id in seen{
        let selected=(||{
          if joy_visual(id).is_none_or(|v|v.kind!=Joy::Picnic){return None}
          let mode=HOME_USE.get_existing(host,Holder::Entity(id)).ok().flatten()?;
          let slot=match mode{1|3=>EquipmentSlot::MainHand,2|4=>EquipmentSlot::OffHand,_=>return None};
          let e=host.entity(id)?;let st=host.living(e)?.equipment(host,slot)?;
          if !ItemResource::of(&st).value(host,&ComponentId::new("minecraft:food")?).is_some_and(|v|matches!(v,Tag::Compound(_))){return None}
          Some((mode,e.known_uuid(host)?))
        })();
        if let Some((mode,uuid))=selected{
          if uses.get(&id).is_none_or(|(old,_,u)|*old!=mode||*u!=uuid){uses.insert(id,(mode,tick,uuid));}
        }else{uses.remove(&id);}
    }
    drop(use_guard);
    let mut motion=MOTION.lock().unwrap_or_else(|e|e.into_inner());
    let m=motion.get_or_insert_with(std::collections::HashMap::new);
    m.retain(|id,_|seen.contains(id));
    let mut gear=GEAR.lock().unwrap_or_else(|e|e.into_inner());
    let g=gear.get_or_insert_with(std::collections::HashMap::new);
    g.retain(|id,_|seen.contains(id));
    let mut armor=ARMOR.lock().unwrap_or_else(|e|e.into_inner());
    let a=armor.get_or_insert_with(std::collections::HashMap::new);
    a.retain(|id,_|seen.contains(id));
    for &id in seen {
        let Some(e)=host.entity(id)else{continue};
        if let Some(pos)=e.position(host) {
            let v=m.entry(id).or_insert(Motion{pos,phase:0.,previous_phase:0.,speed:0.,previous_speed:0.,ground:0.,previous_ground:0.,vertical:0.,previous_vertical:0.});
            let distance=((pos[0]-v.pos[0]).powi(2)+(pos[2]-v.pos[2]).powi(2)).sqrt() as f32;
            v.previous_speed=v.speed;v.previous_phase=v.phase;
            v.previous_ground=v.ground;v.ground=measured_ground_speed(distance);
            let dy=pos[1]-v.pos[1];v.previous_vertical=v.vertical;v.vertical=vertical_delta(dy);
            if !dy.is_finite()||dy.abs()>2.{v.previous_vertical=0.;}
            if !distance.is_finite()||distance>2.{v.previous_ground=0.;}
            let target=if distance>2.{0.}else{(distance*4.).clamp(0.,1.)};
            v.speed+=(target-v.speed)*0.45;
            v.phase+=if distance>2.{0.}else{distance*2.8};
            v.pos=pos;
        }
        if let Some(l)=host.living(e) {
            let equipment=[l.equipment(host,EquipmentSlot::Head),l.equipment(host,EquipmentSlot::Chest),
                l.equipment(host,EquipmentSlot::Legs),l.equipment(host,EquipmentSlot::Feet),
                l.equipment(host,EquipmentSlot::MainHand),l.equipment(host,EquipmentSlot::OffHand)];
            a.insert(id,std::array::from_fn(|i|equipment[i].as_ref().and_then(|s|armor_material(host,s))));
            g.insert(id,equipment);
        }
    }
}

// Fitted armor pieces follow the same bone transforms as the original model.
#[derive(Clone)]
struct ArmorMaterial {texture:String,leggings:String}
static ARMOR:Mutex<Option<std::collections::HashMap<u32,[Option<ArmorMaterial>;4]>>>=Mutex::new(None);
fn armor(name:&str,id:u32,draw:&mut dyn BlockEntityDrawContext) {
    let (slot,part,scale)=match name {
        "AllHead"=>return, // keep WineFox face and ears visible; equipment still protects
        "UpperBody"=>(1,1,[0.60,0.38,0.68]),
        "LeftArm"|"RightArm"=>(1,2,[0.53,0.34,0.53]),
        "LeftLeg"|"RightLeg"=>(2,3,[0.62,0.40,0.62]),
        "LeftLowerLeg"|"RightLowerLeg"=>(2,3,[0.62,0.42,0.62]),
        "LeftFoot"|"RightFoot"=>(3,4,[0.65,0.45,0.65]),
        _=>return
    };
    let materials=ARMOR.lock().unwrap_or_else(|e|e.into_inner());
    let Some(mat)=materials.as_ref().and_then(|m|m.get(&id)).and_then(|a|a[slot].as_ref())else{return};
    static PARTS:std::sync::OnceLock<Vec<ModelPart>>=std::sync::OnceLock::new();
    let parts=PARTS.get_or_init(||{
        let mut mesh=MeshDefinition::new();
        let root=mesh.root();
        let specs=[
            ([-4.,-8.,-4.],[8.,8.,8.],[0,0]),
            ([-4.,-12.,-2.],[8.,12.,4.],[16,16]),
            ([-2.,0.,-2.],[4.,12.,4.],[40,16]),
            ([-2.,0.,-2.],[4.,12.,4.],[0,16]),
            ([-2.,0.,-2.],[4.,6.,4.],[0,16])
        ];
        for (i,(origin,size,uv)) in specs.into_iter().enumerate(){
            mesh.add_or_replace_child(root,&i.to_string(),CubeListBuilder::create().tex_offs(uv[0],uv[1]).add_box(origin,size),PartPose::ZERO);
        }
        let baked=LayerDefinition::create(mesh,64,32).bake_root();
        (0..5).map(|i|baked.get_child(&i.to_string()).unwrap().clone()).collect()
    });
    draw.push();
    // Convert vanilla model coordinates to the upright model's coordinates.
    draw.scale([scale[0],-scale[1],-scale[2]]);
    let texture=if slot==2{&mat.leggings}else{&mat.texture};
    let _=draw.model_part(&parts[part],texture,0xffffff);
    draw.pop();
}
fn armor_material(host:&dyn ClientHost,stack:&ItemStack)->Option<ArmorMaterial> {
    let id=stack.item().id(host);
    let name=id.strip_prefix("minecraft:")?;
    let material=["_helmet","_chestplate","_leggings","_boots"].iter().find_map(|suffix|name.strip_suffix(suffix))?;
    let material=match material {"golden"=>"gold","turtle"=>"turtle_scute",m=>m};
    if !matches!(material,"leather"|"chainmail"|"iron"|"gold"|"diamond"|"netherite"|"turtle_scute"|"armadillo"|"copper") {return None}
    Some(ArmorMaterial{texture:format!("entity/equipment/humanoid/{material}"),leggings:format!("entity/equipment/humanoid_leggings/{material}")})
}

#[cfg(test)]
mod original_joy_tests {
    use super::*;
    fn bone(name:&str)->usize{BONES.iter().position(|b|b.name==name).unwrap()}
    fn approx(a:f32,b:f32){assert!((a-b).abs()<0.0002,"{a} != {b}")}
    #[test]fn source_joy_keyframes_and_molang_are_distinct(){
        let book=joy_frame(Joy::Bookshelf,2.125);
        approx(book[bone("Head")].rot[0],15.);
        approx(book[bone("AllBody")].pos[1],-18.5/24.);
        approx(book[bone("LeftForeArm")].rot[0],-151.39677);
        let computer=joy_frame(Joy::Computer,0.);
        approx(computer[bone("Root")].pos[1],-16./24.);
        approx(computer[bone("LeftLowerLeg")].rot[0],84.5);
        approx(computer[bone("RightLowerLeg")].rot[0],80.5);
        approx(computer[bone("Tail")].rot[1],5.);
        let t=joy_frame(Joy::Computer,1.);
        approx(t[bone("LeftLowerLeg")].rot[0],80.5);
        approx(t[bone("RightLowerLeg")].rot[0],84.5);
        approx(t[bone("Tail")].rot[1],-8.660254);
        let keyboard=joy_frame(Joy::Keyboard,0.0833);
        approx(keyboard[bone("LeftArm")].rot[0],-57.5);
        approx(keyboard[bone("AllBody")].pos[1],-14./24.);
        let more=joy_frame(Joy::Keyboard,0.375);
        assert!((keyboard[bone("LeftForeArm")].rot[1]-more[bone("LeftForeArm")].rot[1]).abs()>0.1);
        for (kind,length) in [(Joy::Bookshelf,6.),(Joy::Computer,4.),(Joy::Keyboard,4.75)]{
            let a=joy_frame(kind,0.25);let b=joy_frame(kind,length+0.25);
            for (a,b) in a.iter().zip(&b){
                for (a,b) in a.pos.iter().chain(a.rot.iter()).chain(a.scale.iter()).zip(b.pos.iter().chain(b.rot.iter()).chain(b.scale.iter())){approx(*a,*b);}
            }
        }
    }
}

#[test]fn original_picnic_and_eating_layers_keep_seated_legs(){
 let idx=|name|BONES.iter().position(|b|b.name==name).unwrap();
 let base=joy_frame(Joy::Picnic,0.);
 let mut main=base;layer_home_use(&mut main,1,0.25);
 let mut off=base;layer_home_use(&mut off,2,0.25);
 let mut drink=base;layer_home_use(&mut drink,3,0.5);
 assert_eq!(base[idx("LeftLeg")].rot,main[idx("LeftLeg")].rot);
 assert_eq!(base[idx("RightLeg")].rot,off[idx("RightLeg")].rot);
 assert_eq!(base[idx("RightArm")].rot,off[idx("RightArm")].rot);
 assert_eq!(base[idx("LeftArm")].rot,main[idx("LeftArm")].rot);
 assert_ne!(main[idx("RightForeArm")].rot,base[idx("RightForeArm")].rot);
 assert_ne!(off[idx("LeftForeArm")].rot,base[idx("LeftForeArm")].rot);
 assert_ne!(drink[idx("RightArm")].rot,main[idx("RightArm")].rot);
}

#[test]fn original_winefox_beg_layers_exact_tail_and_preserves_walk(){
 let idx=|name|BONES.iter().position(|b|b.name==name).unwrap();
 assert_eq!(beg_data::BEG.tracks.len(),12);
 assert_eq!(beg_data::BEG.tracks.iter().map(|t|t.keys.len()).sum::<usize>(),96);
 let base=evaluate(WALK,0.18);
 let mut a=base;layer_beg(&mut a,0.);
 let mut mid=base;layer_beg(&mut mid,0.25);
 let mut end=base;layer_beg(&mut end,0.5);
 assert_eq!(a[idx("Tail")].rot,[0.,30.,0.]);
 assert_eq!(mid[idx("Tail")].rot,[0.,-30.,0.]);
 assert_eq!(end[idx("Tail")].rot,a[idx("Tail")].rot);
 assert_eq!(a[idx("Head")].rot,[0.,0.,15.]);
 assert!((a[idx("LeftForeArm")].rot[0]+135.10922).abs()<0.001);
 for name in ["LeftLeg","RightLeg","AllHead","AllBody"]{
    let i=idx(name);assert_eq!(a[i].rot,base[i].rot);assert_eq!(a[i].pos,base[i].pos);
 }
}
#[test]fn begging_visual_requires_current_uuid(){
 assert!(beg_visual_matches("42",42));
 for (s,u) in [("42",43),("0",0),("",42),("abc",42)]{assert!(!beg_visual_matches(s,u));}
}
#[cfg(test)]
#[test]fn original_gomoku_static_poses_preserve_exact_seated_channels(){
 let idx=|name|BONES.iter().position(|b|b.name==name).unwrap();
 assert_eq!(gomoku_data::GOMOKU.tracks.len(),57);
 assert_eq!(gomoku_data::GAME_WIN.tracks.len(),7);
 assert_eq!(gomoku_data::GAME_LOST.tracks.len(),8);
 let base=joy_frame(Joy::Gomoku,3.);
 assert!(base[idx("Root")].pos.into_iter().zip([0.,-14.25/24.,-2./24.]).all(|(a,b)|(a-b).abs()<1e-6));
 assert_eq!(base[idx("LeftLowerLeg")].rot,[165.,0.,0.]);
 let mut win=base;layer_game_result(&mut win,1);
 let mut lose=base;layer_game_result(&mut lose,2);
 assert!((win[idx("LeftArm")].rot[0]-19.94186).abs()<0.001);
 assert!((lose[idx("Arm")].rot[0]-137.5).abs()<0.001);
 assert_eq!(lose[idx("Eyelid")].scale,[1.,0.78,1.]);
 for name in ["Root","LeftLowerLeg","RightLowerLeg","DownBody"]{
  let i=idx(name);assert_eq!(win[i].pos,base[i].pos);assert_eq!(lose[i].rot,base[i].rot);
 }
 let mut draw=base;layer_game_result(&mut draw,0);
 assert_eq!(draw[idx("LeftArm")].rot,base[idx("LeftArm")].rot);
}

#[test]fn original_native_swing_clock_ignores_old_or_reused_holder(){
 let a=observe_swing(None,42,7,100);
 assert_eq!(elapsed(a,100,0.),None);
 let b=observe_swing(Some(a),42,8,102);
 assert_eq!(elapsed(b,104,0.5),Some(2.5));
 assert_eq!(elapsed(observe_swing(Some(b),42,8,104),104,0.5),Some(2.5));
 assert_eq!(elapsed(b,111,0.),None);
 assert_eq!(elapsed(observe_swing(Some(b),43,8,105),105,0.),None);
 assert_eq!(elapsed(observe_swing(Some(b),42,0,105),105,0.),None);
 let wrap=SwingVisual{uuid:42,seq:9,start:Some(u32::MAX)};
 assert_eq!(elapsed(wrap,0,0.25),Some(1.25));
}
#[test]fn original_winefox_swing_keys_preserve_other_joints(){
 let idx=|name|BONES.iter().position(|b|b.name==name).unwrap();
 let ra=idx("RightArm");let rf=idx("RightForeArm");
 assert_eq!(swing_data::SWING.tracks.len(),2);
 assert_eq!(swing_data::SWING.tracks.iter().map(|t|t.keys.len()).sum::<usize>(),14);
 let base=evaluate(WALK,0.18);
 let mut frame=base;layer_swing(&mut frame,0.0833);
 for (k,expected) in [3.52,-1.12,-18.13].into_iter().enumerate(){
    assert!((frame[ra].rot[k]-base[ra].rot[k]-expected).abs()<0.001);
 }
 assert!((frame[rf].rot[0]-base[rf].rot[0]+122.5).abs()<0.001);
 for i in 0..N{if i!=ra&&i!=rf{assert_eq!(frame[i].rot,base[i].rot);} assert_eq!(frame[i].pos,base[i].pos);assert_eq!(frame[i].scale,base[i].scale);}
 for time in [0.,0.375,0.6,f32::NAN]{let mut v=base;layer_swing(&mut v,time);assert_eq!(v[ra].rot,base[ra].rot);assert_eq!(v[rf].rot,base[rf].rot);}
}

#[cfg(test)]
mod swim_stand_tests{
 use super::*;
 #[test]fn native_water_pose_priority(){
  assert_eq!(water_clip(Pose::Swimming,true),Some(false));
  assert_eq!(water_clip(Pose::Swimming,false),Some(false));
  assert_eq!(water_clip(Pose::Standing,true),Some(true));
  assert_eq!(water_clip(Pose::Standing,false),None);
  for pose in [Pose::Dying,Pose::Sleeping,Pose::Sitting]{assert_eq!(water_clip(pose,true),None);}
 }
 #[test]fn original_swim_stand_channels_and_expressions(){
  assert_eq!(swim_stand_data::SWIM_STAND.tracks.iter().map(|t|t.keys.len()).sum::<usize>(),763);
  let a=swim_stand_frame(0.,8.,40.);
  assert_eq!(a[swim_stand_data::ALL_BODY].rot,[20.,20.,-6.]);
  assert_eq!(a[swim_stand_data::M_HEAD].rot,[-20.,-20.,0.]);
  let root=BONES.iter().position(|b|b.name=="Root").unwrap();
  assert_eq!(a[root].pos,[0.,1.5/24.,0.]);
  let b=swim_stand_frame(0.6667,0.,0.);
  assert_eq!(b[root].pos,[0.;3]);
  let c=swim_stand_frame(1.33333,8.,40.);
  assert_eq!(c[root].pos,a[root].pos);
  assert_eq!(swim_stand_frame(0.,100.,0.)[swim_stand_data::ALL_BODY].rot[0],30.);
  assert_eq!(swim_stand_frame(0.,f32::NAN,f32::NAN)[swim_stand_data::ALL_BODY].rot,[0.;3]);
 }
 #[test]fn measured_horizontal_speed_ignores_teleport(){
  assert_eq!(measured_ground_speed(0.25),5.);
  assert_eq!(measured_ground_speed(0.),0.);
  assert_eq!(measured_ground_speed(41.),0.);
  assert_eq!(measured_ground_speed(f32::NAN),0.);
 }
}

#[cfg(test)]
mod ride_animation_tests{
 use super::*;
 fn bone(name:&str)->usize{BONES.iter().position(|b|b.name==name).unwrap()}
 #[test]fn real_passenger_relation_and_vehicle_kind_required(){
  for n in ["minecraft:oak_boat","minecraft:oak_chest_boat","minecraft:bamboo_raft","minecraft:bamboo_chest_raft","minecraft:boat"]{
   assert_eq!(ride_kind(Some(true),Some(n)),Some(Ride::Boat));
   assert_eq!(ride_kind(Some(false),Some(n)),None);
   assert_eq!(ride_kind(None,Some(n)),None);
  }
  for n in ["minecraft:camel","minecraft:happy_ghast","minecraft:minecart","touhou_little_maid:chair","custom:oak_boat"]{
   assert_eq!(ride_kind(Some(true),Some(n)),Some(Ride::Chair));
  }
  assert_eq!(ride_kind(Some(true),None),None);
 }
 #[test]fn original_pose_priority_preserves_death_sleep_and_swim(){
  for p in [Pose::Dying,Pose::Sleeping,Pose::Swimming]{assert_eq!(native_render_pose(p,true,true,true,Some(Ride::Boat)),p);}
  assert_eq!(native_render_pose(Pose::Standing,false,false,false,Some(Ride::Chair)),Pose::Sitting);
  assert_eq!(native_render_pose(Pose::Crouching,false,false,false,Some(Ride::Boat)),Pose::Sitting);
  assert_eq!(native_render_pose(Pose::Standing,false,false,false,None),Pose::Standing);
  assert_eq!(native_render_pose(Pose::Standing,false,true,false,None),Pose::Sitting);
 }
 #[test]fn original_chair_and_boat_tracks_and_sine_axes(){
  assert_eq!(ride_data::CHAIR.tracks.len(),69);assert_eq!(ride_data::CHAIR_SINES.len(),12);
  assert_eq!(ride_data::BOAT.tracks.len(),34);
  let c=ride_frame(Ride::Chair,0.);let b=ride_frame(Ride::Boat,0.);
  assert_eq!(c[bone("Root")].pos,[0.,-16./24.,0.]);
  assert_eq!(c[bone("RightLeg")].rot,[-82.5,0.,0.]);
  assert_eq!(c[bone("RightLowerLeg")].rot,[80.5,0.,0.]);
  assert_eq!(ride_frame(Ride::Chair,0.5)[bone("RightLowerLeg")].rot,[82.5,0.,0.]);
  assert_eq!(ride_frame(Ride::Chair,4.)[bone("RightLowerLeg")].rot,c[bone("RightLowerLeg")].rot);
  assert_eq!(b[bone("Root")].rot,[-90.,0.,0.]);
  assert_eq!(b[bone("Root")].pos,[0.,0.75,0.625]);
  assert_eq!(ride_frame(Ride::Boat,12.)[bone("Root")].rot,b[bone("Root")].rot);
 }
}

#[cfg(test)]
mod original_jump_tests{
 use super::*;
 fn bone(n:&str)->usize{BONES.iter().position(|b|b.name==n).unwrap()}
 #[test]fn ground_state_requires_live_uuid_and_authoritative_false(){
  assert_eq!(airborne_value(Some(22),Some(false),true),"22");
  for (u,g,a) in [(Some(22),Some(true),true),(Some(22),None,true),(Some(0),Some(false),true),(None,Some(false),true),(Some(22),Some(false),false)]{assert_eq!(airborne_value(u,g,a),"");}
  assert!(beg_visual_matches("22",22));assert!(!beg_visual_matches("22",23));
 }
 #[test]fn jump_visual_priority(){
  for p in [Pose::Dying,Pose::Sleeping,Pose::Swimming,Pose::Sitting]{assert_eq!(jump_allowed(p,false,Some(0.2)),None);}
  assert_eq!(jump_allowed(Pose::Standing,true,Some(0.2)),None);
  assert_eq!(jump_allowed(Pose::Standing,false,None),None);
  assert_eq!(jump_allowed(Pose::Standing,false,Some(0.2)),Some(0.2));
 }
 #[test]fn original_jump_tracks_and_molang(){
  let frame=jump_frame(0.,0.,0.,false,true);
  assert_eq!(frame[bone("LeftLeg")].rot[0],-39.);
  assert_eq!(frame[bone("LeftLowerLeg")].rot[0],92.5);
  assert_eq!(frame[bone("LeftArm")].rot,[30.,0.,20.]);
  assert_eq!(frame[bone("RightArm")].rot,[0.,0.,-20.]);
  assert_eq!(frame[bone("LeftForeArm")].rot[0],-50.);
  assert_eq!(frame[bone("RightForeArm")].rot[0],-80.);
  let up=jump_frame(0.375,20.,7.,true,false);
  let down=jump_frame(0.375,20.,-7.,true,false);
  assert_eq!(up[bone("LeftLeg")].rot[0],-36.6);
  assert_eq!(up[bone("AllBody")].rot[0],30.);
  assert_eq!(up[bone("DownBody")].rot[0],-40.);
  assert_eq!(up[bone("clothe")].rot[0],-37.5);
  assert!(up[bone("LeftArm")].rot[2]<down[bone("LeftArm")].rot[2]);
  assert_eq!(jump_frame(0.75,0.,0.,false,true)[bone("LeftLeg")].rot,frame[bone("LeftLeg")].rot);
  assert_eq!(vertical_delta(0.2),4.);assert_eq!(vertical_delta(f64::NAN),0.);assert_eq!(vertical_delta(10.),0.);
 }
}
