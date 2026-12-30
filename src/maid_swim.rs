//! Original MaidSwimJumpTask + vanilla Swim. The old generic Float goal
//! jumped even during underwater navigation. Keep native buoyant navigation,
//! but only request JumpControl when the actual water/lava and route allow it.
use mod_api::*;
fn can_jump(depth:f64,eye:f64,lava:bool,underwater:bool,done:bool)->bool{
 if underwater||!done||!depth.is_finite()||!eye.is_finite(){return false}
 let threshold=if eye<0.4{0.}else{0.4};
 lava||depth>threshold
}
fn roll(v:f32)->bool{v.is_finite()&&v>=0.&&v<0.8}
pub fn tick(h:&mut dyn ServerHost,level:LevelRef,maids:&[EntityRef]){
 for &e in maids{
  if h.entity(e.id())!=Some(e)||e.level(h)!=Some(level){continue}
  let water=e.is_in_water(h)==Some(true);let lava=e.is_in_lava(h)==Some(true);
  if !water&&!lava||e.is_under_water(h)!=Some(false)||e.is_passenger(h)!=Some(false)||
     super::maid_animals::breath_active(e.id()){continue}
  let (Some(m),Some(li),Some(eye))=(h.mob(e),h.living(e),e.eye_height(h))else{continue};
  if li.alive(h)!=Some(true)||li.is_sleeping(h)!=Some(false)||m.no_ai(h)!=Some(false)||m.is_done(h)!=Some(true){continue}
  let depth=if water{
   let Some(fluids)=e.fluid_heights(h)else{continue};
   fluids.into_iter().find(|(name,_)|name=="minecraft:water").map_or(0.,|(_,height)|height)
  }else{0.};
  if !can_jump(depth,eye,lava,false,true){continue}
  if level.with_random(h,|rng|roll(rng.next_float())).unwrap_or(false){let _=m.jump(h);}
 }
}
#[test]fn original_surface_swim_threshold_and_navigation(){
 assert!(!can_jump(0.4,1.62,false,false,true));
 assert!(can_jump(0.401,1.62,false,false,true));
 assert!(can_jump(0.01,0.3,false,false,true));
 assert!(!can_jump(0.,0.3,false,false,true));
 assert!(can_jump(0.,1.62,true,false,true));
 assert!(!can_jump(0.9,1.62,false,true,true));
 assert!(!can_jump(0.9,1.62,false,false,false));
 assert!(!can_jump(f64::NAN,1.62,true,false,true));
 assert!(!can_jump(1.,f64::INFINITY,false,false,true));
 assert!(roll(0.));assert!(roll(0.799));assert!(!roll(0.8));assert!(!roll(f32::NAN));
}

