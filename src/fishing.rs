//! Original maid fishing adapted to NCLR's native NPC bobber (visual only).
//! The server owns the real catch clock and only rolls actual native loot.
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

const MAX_ACTIVE:usize=24;
const CAST_TICKS:u16=12;
const FISH:&str="minecraft:gameplay/fishing/fish";
const JUNK:&str="minecraft:gameplay/fishing/junk";
const TREASURE:&str="minecraft:gameplay/fishing/treasure";
type Key=(String,u32);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Stage { Flying(u16), Lure(u16), Approach(u16), Bite{left:u16,reel:u16} }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Note { None, Approaching, Bite, Reel }
#[derive(Clone,Copy)]
struct Clock { stage:Stage, rng:u64 }
impl Clock {
    fn draw(&mut self,bound:u32)->u32 {
        self.rng=self.rng.wrapping_add(0x9e3779b97f4a7c15);
        let mut z=self.rng;z=(z^(z>>30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z=(z^(z>>27)).wrapping_mul(0x94d049bb133111eb);
        ((z^(z>>31))%u64::from(bound.max(1))) as u32
    }
    fn between(&mut self,min:u16,max:u16)->u16{min+self.draw(u32::from(max-min+1)) as u16}
    fn step(&mut self,lure:u32,rain:bool,sky:bool)->Note {
        // Original rain: 25% extra decrement; covered water: 50% slower.
        let mut speed=1u16;
        if rain&&self.draw(4)==0{speed+=1;}
        if !sky&&self.draw(2)==0{speed=speed.saturating_sub(1);}
        match self.stage{
            Stage::Flying(n) if n>1=>self.stage=Stage::Flying(n-1),
            Stage::Flying(_)=>{
                let n=self.between(100,600).saturating_sub(lure.min(6)as u16*100).max(1);
                self.stage=Stage::Lure(n);
            }
            Stage::Lure(n) if n>speed=>self.stage=Stage::Lure(n-speed),
            Stage::Lure(_)=>{self.stage=Stage::Approach(self.between(20,80));return Note::Approaching;}
            Stage::Approach(n) if n>speed=>self.stage=Stage::Approach(n-speed),
            Stage::Approach(_)=>{
                let left=self.between(20,40);let reel=self.between(2,10);
                self.stage=Stage::Bite{left,reel};return Note::Bite;
            }
            Stage::Bite{left,reel} if left>reel=>self.stage=Stage::Bite{left:left-1,reel},
            Stage::Bite{..}=>return Note::Reel,
        } Note::None
    }
}
struct Session {
    maid:EntityRef, uuid:u128, owner:u128, seat:EntityRef, seat_uuid:u128,
    origin:[f64;3], water:[i32;3], rod:ItemStack, clock:Clock,
    last:i64, open:bool, rain:bool, sky:bool,
}
static SESSIONS:OnceLock<Mutex<HashMap<Key,Session>>>=OnceLock::new();
static PARTICLES:OnceLock<[ParticleKey;3]>=OnceLock::new();
static FISHING_POSE:AttachmentType<bool>=AttachmentType{
    namespace:"touhou_little_maid",name:"fishing_pose",default:||false,copy_on_death:false,sync:true,
    codec:Some(AttachmentCodec{
        encode:|v|Ok([("fish".into(),Tag::Byte(i8::from(*v)))].into()),
        decode:|d|match d.get(&"fish".into()){Some(Tag::Byte(v))=>Ok(*v!=0),_=>Err(AttachmentError::Decode)}
    })
};
static CLIENT_POSE:OnceLock<Mutex<HashSet<u32>>>=OnceLock::new();
fn set_pose(h:&mut dyn ServerHost,e:EntityRef,v:bool){
    let holder=Holder::Entity(e.id());
    if FISHING_POSE.get_existing(h,holder).ok().flatten().unwrap_or(false)!=v{let _=FISHING_POSE.set(h,holder,v);}
}
pub fn visual(id:u32)->bool{CLIENT_POSE.get_or_init(||Mutex::new(HashSet::new())).lock().unwrap_or_else(|e|e.into_inner()).contains(&id)}
pub fn client_tick(h:&mut dyn ClientHost,seen:&HashSet<u32>){
    let poses=seen.iter().copied().filter(|id|FISHING_POSE.get_existing(h,Holder::Entity(*id)).ok().flatten()==Some(true)).collect();
    *CLIENT_POSE.get_or_init(||Mutex::new(HashSet::new())).lock().unwrap_or_else(|e|e.into_inner())=poses;
}
pub fn join(h:&mut dyn ServerHost,e:EntityRef){set_pose(h,e,false);}
#[derive(Default)]
struct QueryQueue { tick:i64, used:u8, pending:Vec<(u32,i64)> }
static QUERIES:OnceLock<Mutex<HashMap<String,QueryQueue>>>=OnceLock::new();
static MOUNTED:OnceLock<Mutex<HashMap<u32,(u128,EntityRef)>>>=OnceLock::new();
fn query_map()->std::sync::MutexGuard<'static,HashMap<String,QueryQueue>>{
    QUERIES.get_or_init(||Mutex::new(HashMap::new())).lock().unwrap_or_else(|e|e.into_inner())
}
fn mounts()->std::sync::MutexGuard<'static,HashMap<u32,(u128,EntityRef)>>{
    MOUNTED.get_or_init(||Mutex::new(HashMap::new())).lock().unwrap_or_else(|e|e.into_inner())
}
/// One expensive seat/water search per dimension per 10-tick work slice,
/// in a fair queue. Drop stale requests after 50 actual ticks.
fn query_permit(dim:&str,id:u32,now:i64)->bool{
    let mut map=query_map();let q=map.entry(dim.to_owned()).or_default();
    if q.tick!=now{q.tick=now;q.used=0;}
    q.pending.retain(|(_,t)|now>=*t&&now-*t<=50);
    if let Some(entry)=q.pending.iter_mut().find(|v|v.0==id){entry.1=now;}
    else if q.pending.len()<128{q.pending.push((id,now));}
    if q.used>=1||q.pending.first().is_none_or(|v|v.0!=id){return false}
    q.pending.remove(0);q.used+=1;true
}
fn sessions()->std::sync::MutexGuard<'static,HashMap<Key,Session>> {
    SESSIONS.get_or_init(||Mutex::new(HashMap::new())).lock().unwrap_or_else(|e|e.into_inner())
}
pub fn register(r:&mut dyn Registrar){let _=PARTICLES.set([r.particle_key("minecraft:fishing"),r.particle_key("minecraft:bubble"),r.particle_key("minecraft:splash")]);}
pub fn reset(){sessions().clear();query_map().clear();mounts().clear();}
pub fn has_active()->bool{!sessions().is_empty()}
fn key(h:&dyn Host,level:LevelRef,id:u32)->Option<Key>{Some((level.dimension().id(h)?,id))}
fn distance2(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|(a[i]-b[i]).powi(2)).sum()}
fn center(p:[i32;3])->[f64;3]{p.map(|v|f64::from(v)+0.5)}
fn above(p:[i32;3])->[i32;3]{[p[0],p[1]+1,p[2]]}
fn air(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{
    l.block_state(h,p).is_some_and(|s|h.block_states().is_air(s)==Some(true))
}
fn surface(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{
    l.is_loaded(h,p)&&l.is_loaded(h,above(p))
    &&l.block(h,p).is_some_and(|b|b.id(h)=="minecraft:water")
    &&air(h,l,above(p))
}
fn seat_valid(h:&mut dyn ServerHost,seat:EntityRef,owner:u128)->bool{
    let Some(kind)=seat.kind(h)else{return false};let id=kind.id(h);
    if id==super::chair::KIND {super::owner_id(h,seat.id())==Some(owner)}
    else {id.starts_with("minecraft:")&&(id=="minecraft:boat"||id.ends_with("_boat")||id.ends_with("_raft"))}
}
// Original four 5x5 layers: below surface must be water; above layers air/lily;
// never accept flowing water, solid obstruction or an unloaded position.
fn layer_type(h:&dyn Host,l:LevelRef,p:[i32;3])->u8{
    if !l.is_loaded(h,p){return 2}
    if air(h,l,p)||l.block(h,p).is_some_and(|b|b.id(h)=="minecraft:lily_pad"){return 0}
    if l.fluid_state(h,p).is_some_and(|f|f.is_source()&&f.fluid.id(h)=="minecraft:water"){
        let [x,y,z]=p.map(f64::from);
        if l.has_collisions(h,[x+0.001,y+0.001,z+0.001,x+0.999,y+0.999,z+0.999])==Some(false){return 1}
    }
    2
}
fn open_layers(layers:[u8;4])->bool{
    layers[0]==1&&layers[1]==1&&layers[2]==0&&layers[3]==0
}
fn open_water(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{
    let mut layers=[2;4];
    for (i,dy) in (-1..=2).enumerate(){
        let first=layer_type(h,l,[p[0]-2,p[1]+dy,p[2]-2]);
        if first==2{return false}
        for dx in -2..=2{for dz in -2..=2{
            if layer_type(h,l,[p[0]+dx,p[1]+dy,p[2]+dz])!=first{return false}
        }}
        layers[i]=first;
    }
    open_layers(layers)
}
// Native NPC bobbers have actual flight and client lines, but no readable
// position/catch state. Solve their 0.92 drag & -0.03 gravity for a loaded
// water target, then reject any predicted blocked trajectory. In-game hooks
// can still be affected by other mods, so this is a conservative cast model.
fn cast_velocity(from:[f64;3],to:[f64;3])->[f64;3]{
    let mut coeff=0.;let mut unit=1.;let mut fall=0.;let mut y=0.;
    for _ in 0..CAST_TICKS{coeff+=unit;unit*=0.92;fall-=0.03;y+=fall;fall*=0.92;}
    [(to[0]-from[0])/coeff,(to[1]-from[1]-y)/coeff,(to[2]-from[2])/coeff]
}
fn cast_clear(h:&dyn Host,l:LevelRef,from:[f64;3],target:[i32;3],mut v:[f64;3])->bool{
    let mut p=from;
    if !v.iter().all(|v|v.is_finite()&&v.abs()<=1.5){return false}
    for _ in 0..CAST_TICKS{
        v[1]-=0.03;let q=std::array::from_fn(|i|p[i]+v[i]);
        if !l.is_loaded(h,q.map(|x|x.floor()as i32))||
            !l.clip(h,p,q,ClipBlock::Collider,ClipFluid::None).is_some_and(|hit|hit.miss&&!hit.world_border){return false}
        if q.map(|x|x.floor()as i32)==target{return true}
        if l.block(h,q.map(|x|x.floor()as i32)).is_some_and(|b|b.id(h)=="minecraft:water"){return false}
        p=q;v=v.map(|x|x*0.92);
    }
    false
}
fn target(h:&dyn Host,l:LevelRef,at:[f64;3],eye:[f64;3],home:Option<[f64;3]>)->Option<([i32;3],[f64;3])>{
    let base=at.map(|v|v.floor()as i32);
    // Prefer the nearest water in the original <6 block search range.
    for ring in 0i32..=5{for dy in [-1,0,-2,1,-3,2,3]{for dx in -ring..=ring{for dz in -ring..=ring{
        if dx.abs().max(dz.abs())!=ring{continue}
        let p=[base[0]+dx,base[1]+dy,base[2]+dz];let to=center(p);
        if distance2(at,to)>=36.||!super::maid_inventory::home_allows(home,to)||!surface(h,l,p){continue}
        let v=cast_velocity(eye,to);if cast_clear(h,l,eye,p,v){return Some((p,v))}
    }}}}
    None
}
fn effect(h:&mut dyn ServerHost,l:LevelRef,p:[i32;3],which:usize,count:i32){
    if let Some(keys)=PARTICLES.get(){
        l.send_particles(h,&ParticleOptions::simple(keys[which]),None,[f64::from(p[0])+0.5,f64::from(p[1])+0.96,f64::from(p[2])+0.5],[0.16,0.03,0.16],0.03,count);
    }
}
fn reel(h:&mut dyn ServerHost,s:&Session)->bool{
    if h.entity(s.maid.id()).is_some_and(|e|e==s.maid&&e.uuid(h)==Some(s.uuid)){
        let removed=s.maid.reel_in_fishing_hook(h);set_pose(h,s.maid,false);removed
    }else{false}
}
pub fn dismount_if_inactive(h:&mut dyn ServerHost,e:EntityRef,active:bool){
    if active{return}
    set_pose(h,e,false);
    let old=mounts().remove(&e.id());
    if let Some((uuid,seat))=old{
        if e.uuid(h)==Some(uuid)&&e.vehicle(h)==Some(seat){let _=e.stop_riding(h);}
    }
}
pub fn leave(h:&mut dyn ServerHost,id:u32){
    let old:Vec<_>={let mut map=sessions();let keys:Vec<_>=map.iter().filter(|(k,s)|k.1==id||s.seat.id()==id).map(|(k,_)|k.clone()).collect();keys.into_iter().filter_map(|k|map.remove(&k)).collect()};
    for s in old{reel(h,&s);}
    query_map().values_mut().for_each(|q|q.pending.retain(|v|v.0!=id));
}
pub fn forget(h:&mut dyn ServerHost,id:u32){
    leave(h,id);mounts().retain(|maid,(_,seat)|*maid!=id&&seat.id()!=id);
}
pub fn prepare(h:&mut dyn ServerHost,l:LevelRef,e:EntityRef,owner:u128,home:Option<[f64;3]>){
    let (Some(k),Some(now),Some(at),Some(eye),Some(uuid),Some(mob))=(key(h,l,e.id()),l.game_time(h),e.position(h),e.eye_position(h),e.uuid(h),h.mob(e))else{return};
    if sessions().contains_key(&k){mob.stop(h);return}
    if !super::maid_work::ready(h,e,22){mob.stop(h);return}
    if let Some(seat)=e.vehicle(h){
        mob.stop(h);
        if !seat_valid(h,seat,owner)||sessions().keys().filter(|v|v.0==k.0).count()>=MAX_ACTIVE{return}
        if !query_permit(&k.0,e.id(),now){return}
        let (Some(seat_uuid),Some(rod))=(seat.uuid(h),h.living(e).and_then(|v|v.equipment(h,EquipmentSlot::MainHand)))else{return};
        let Some((water,vel))=target(h,l,at,eye,home)else{return};
        let Some(seed)=l.with_random(h,|r|r.next_long()as u64)else{return};
        let _=mob.look_at(h,center(water));
        // Start the authoritative clock only after native NPC cast succeeds.
        if e.launch_fishing_hook(h,vel).is_none(){return}
        let _=e.play_sound(h,"minecraft:entity.fishing_bobber.throw",0.5,0.8);
        set_pose(h,e,true);super::rig::attack(h,e);
        sessions().insert(k,Session{maid:e,uuid,owner,seat,seat_uuid,origin:at,water,rod,clock:Clock{stage:Stage::Flying(CAST_TICKS),rng:seed},last:now,open:true,rain:false,sky:true});
        return
    }
    if !query_permit(&k.0,e.id(),now){return}
    let Some(near)=l.entities_in(h,[at[0]-6.,at[1]-3.,at[2]-6.],[at[0]+6.,at[1]+3.,at[2]+6.])else{return};
    let mut best=None;let mut d2=36.;
    for seat in near.into_iter().take(64){
        if !seat_valid(h,seat,owner)||seat.passengers(h).is_none_or(|v|!v.is_empty()){continue}
        let Some(pos)=seat.position(h)else{continue};
        let d=distance2(at,pos);
        if d>=d2||!super::maid_inventory::home_allows(home,pos)||l.line_of_sight(h,eye,[pos[0],pos[1]+0.5,pos[2]])!=Some(true){continue}
        best=Some((seat,pos));d2=d;
    }
    if let Some((seat,pos))=best{
        if d2<4.{mob.stop(h);if e.start_riding(h,seat,true)&&e.vehicle(h)==Some(seat){mounts().insert(e.id(),(uuid,seat));}}
        else{let _=mob.move_to(h,pos,0.6);let _=mob.look_at(h,pos);}
    }else{mob.stop(h);}
}
fn valid(h:&mut dyn ServerHost,l:LevelRef,s:&Session,blocked:&HashSet<u32>)->bool{
    let e=s.maid;let id=e.id();
    if blocked.contains(&id)||h.entity(id)!=Some(e)||e.uuid(h)!=Some(s.uuid)||e.level(h)!=Some(l)
        ||h.living(e).and_then(|v|v.alive(h))!=Some(true)||super::owner_id(h,id)!=Some(s.owner)
        ||super::waiting(h,id)||super::maid_inventory::standing(h,id)
        ||super::maid_inventory::work_mode(h,id)!=22
        ||super::maid_inventory::favor_level(super::maid_inventory::favor(h,id))<super::maid_work::required_level(22)
        ||super::maid_schedule::current(h,l,id)!=super::maid_schedule::Phase::Work{return false}
    if e.vehicle(h)!=Some(s.seat)||s.seat.uuid(h)!=Some(s.seat_uuid)||!seat_valid(h,s.seat,s.owner){return false}
    if e.position(h).is_none_or(|a|distance2(a,s.origin)>2.25||distance2(a,center(s.water))>=36.)||!surface(h,l,s.water){return false}
    let home=super::maid_inventory::home(h,e).or_else(||super::maid_schedule::work_center(h,l,e));
    if !super::maid_inventory::home_allows(home,center(s.water)){return false}
    h.living(e).and_then(|v|v.equipment(h,EquipmentSlot::MainHand)).is_some_and(|r|r.count()==s.rod.count()&&r.is_stackable_with(&s.rod))
}
// Vanilla 85 fish (-1 quality), 10 junk (-2), 5 treasure (+2).
// The generic NCLR roll_loot API has no hook/open-water or luck parameter;
// select the native subtable using the original weights, then roll it.
fn weights(luck:f64,open:bool)->[u32;3]{
    let n=if luck.is_finite(){luck.clamp(-16.,16.)}else{0.};
    let w=|base:f64,quality:f64|(base+n*quality).floor().max(0.)as u32;
    [w(85.,-1.),w(10.,-2.),if open{w(5.,2.)}else{0}]
}
fn category(w:[u32;3],n:u32)->&'static str{
    if n<w[0]{FISH}else if n<w[0]+w[1]{JUNK}else{TREASURE}
}
fn catch(h:&mut dyn ServerHost,l:LevelRef,s:&mut Session){
    let e=s.maid;let Some(living)=h.living(e)else{return};
    let Some(rod)=living.equipment(h,EquipmentSlot::MainHand)else{return};
    let luck=f64::from(super::range::enchant(&rod,"minecraft:luck_of_the_sea"))+living.attribute_value(h,"minecraft:luck").unwrap_or(0.);
    let w=weights(luck,s.open&&open_water(h,l,s.water));let table=category(w,s.clock.draw(w.iter().sum()));
    let at=center(s.water);
    let Ok(Some(loot))=l.roll_loot(h,table,at,Some(&rod),Some(e))else{return};
    if h.transaction(|h,_|{
        let next=rod.hurt_and_break(h,l,1,None).map_err(|_|())?;
        if living.set_equipment(h,EquipmentSlot::MainHand,next)!=Ok(true){return Err(())}
        Ok::<(),()>(())
    }).is_err(){return}
    let pos=e.position(h).unwrap_or(at);
    for stack in loot{
        if let Some(left)=super::maid_inventory::store_loot(h,e,stack){let _=l.spawn_item(h,pos[0],pos[1]+0.5,pos[2],left,10);}
        let _=l.award_experience(h,pos[0],pos[1]+0.5,pos[2],u32::from(s.clock.between(1,6)));
    }
    super::rig::attack(h,e);
    let _=e.play_sound(h,"minecraft:entity.fishing_bobber.retrieve",1.,0.8);
}
pub fn tick(h:&mut dyn ServerHost,l:LevelRef,blocked:&HashSet<u32>){
    let (Some(dim),Some(now))=(l.dimension().id(h),l.game_time(h))else{return};
    let keys:Vec<_>=sessions().keys().filter(|k|k.0==dim).cloned().collect();
    for k in keys{
        let Some(mut s)=sessions().remove(&k)else{continue};
        if now==s.last{sessions().insert(k,s);continue}
        if now!=s.last.saturating_add(1)||!valid(h,l,&s,blocked){reel(h,&s);continue}
        s.last=now;
        if now.rem_euclid(20)==i64::from(s.maid.id()%20)||matches!(s.clock.stage,Stage::Flying(1)){
            s.rain=l.is_raining_at(h,above(s.water))==Some(true);
            s.sky=l.can_see_sky(h,above(s.water))==Some(true);
            if matches!(s.clock.stage,Stage::Approach(_)|Stage::Bite{..}){s.open&=open_water(h,l,s.water);}
        }
        let lure=super::range::enchant(&s.rod,"minecraft:lure");
        let note=s.clock.step(lure,s.rain,s.sky);
        match note{
            Note::Approaching=>{s.open=open_water(h,l,s.water);effect(h,l,s.water,0,2);}
            Note::Bite=>{
                s.open&=open_water(h,l,s.water);
                effect(h,l,s.water,1,6);effect(h,l,s.water,2,5);
                let _=l.play_sound(h,"minecraft:entity.fishing_bobber.splash",[f64::from(s.water[0])+0.5,f64::from(s.water[1])+0.96,f64::from(s.water[2])+0.5],SoundSource::Neutral,0.25,1.);
            }
            Note::Reel=>{if reel(h,&s){catch(h,l,&mut s);}continue}
            Note::None=>{if matches!(s.clock.stage,Stage::Approach(_))&&now.rem_euclid(10)==i64::from(s.maid.id()%10){effect(h,l,s.water,0,2);}}
        }
        sessions().insert(k,s);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn timing_stages_and_lure(){
        let mut plain=Clock{stage:Stage::Flying(1),rng:123};
        let mut lure=plain;plain.step(0,false,true);lure.step(3,false,true);
        let (Stage::Lure(a),Stage::Lure(b))=(plain.stage,lure.stage)else{panic!()};
        assert!((100..=600).contains(&a));assert_eq!(b,a.saturating_sub(300).max(1));
        for _ in 0..a{plain.step(0,false,true);}
        assert!(matches!(plain.stage,Stage::Approach(20..=80)));
        let Stage::Approach(n)=plain.stage else{panic!()};
        for _ in 0..n{plain.step(0,false,true);}
        assert!(matches!(plain.stage,Stage::Bite{left:20..=40,reel:2..=10}));
        for _ in 0..40{if plain.step(0,false,true)==Note::Reel{return}}
        panic!("never reeled")
    }
    #[test]fn original_weights_and_no_treasure_when_closed(){
        assert_eq!(weights(0.,true),[85,10,5]);assert_eq!(weights(3.,true),[82,4,11]);
        assert_eq!(weights(3.,false),[82,4,0]);
        assert_eq!(category([85,10,5],84),FISH);assert_eq!(category([85,10,5],85),JUNK);assert_eq!(category([85,10,5],95),TREASURE);
        assert!((0..86).all(|i|category([82,4,0],i)!=TREASURE));
        assert!(open_layers([1,1,0,0]));assert!(!open_layers([1,2,0,0]));assert!(!open_layers([1,0,1,0]));
    }
    #[test]fn bounded_fair_search(){
        let d="test:fishing_queue";
        assert!(query_permit(d,1,100));assert!(!query_permit(d,2,100));assert!(!query_permit(d,3,100));
        assert!(!query_permit(d,1,110));assert!(query_permit(d,2,110));
        assert!(query_permit(d,3,120));assert!(query_permit(d,1,130));
        query_map().remove(d);
    }
    #[test]fn native_arc_lands_at_requested_target(){
        for to in [[5.5,64.5,1.5],[-3.5,63.5,-2.5],[1.5,67.5,1.5]]{
            let from=[0.5,65.8,0.5];let mut v=cast_velocity(from,to);let mut p=from;
            for _ in 0..CAST_TICKS{v[1]-=0.03;for i in 0..3{p[i]+=v[i];v[i]*=0.92;}}
            assert!(distance2(p,to)<1e-10);
        }
    }
}
