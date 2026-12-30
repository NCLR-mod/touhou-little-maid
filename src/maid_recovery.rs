//! Original EntityMaid.randomRestoreHealth at TartaricAcid/TouhouLittleMaid
//! 8a3ac5e9: each entity tick has a 0.0025 chance to restore one health point
//! if injured, with 7–9 red entity-effect particles (no synthetic food).
use mod_api::*;
fn eligible(hp:f32,max:f32)->bool{hp.is_finite()&&max.is_finite()&&hp>0.&&hp<max}
fn roll(r:f32)->bool{r.is_finite()&&r>=0.&&r<0.0025}
fn count(n:i32)->u32{7+n.clamp(0,2) as u32}
pub fn tick(h:&mut dyn ServerHost,level:LevelRef,maids:&[EntityRef],particle:Option<ParticleKey>){
 for &e in maids{
  if h.entity(e.id())!=Some(e)||e.level(h)!=Some(level){continue}
  let Some(l)=h.living(e)else{continue};
  let (Some(hp),Some(max))=(l.health(h),l.max_health(h))else{continue};
  if !eligible(hp,max){continue}
  let Some(n)=level.with_random(h,|r|if roll(r.next_float()){Some(count(r.next_int_bound(3).unwrap_or(0)))}else{None}).flatten()else{continue};
  // Only a real successful native heal can show a recovery particle.
  if !l.heal(h,1.)||l.health(h).is_none_or(|after|!after.is_finite()||after<=hp){continue}
  let (Some(key),Some(pos),Some(size))=(particle,e.position(h),e.dimensions(h))else{continue};
  let width=f64::from(size[0]).clamp(0.1,2.);
  let height=f64::from(size[1]).clamp(0.1,4.);
  let mut options=ParticleOptions::simple(key);options.color=[0.9,0.1,0.1,1.0];
  let _=level.send_particles(h,&options,None,[pos[0],pos[1]+height*0.5,pos[2]],[width,height*0.5,width],0.02,n as i32);
 }
}
#[test]fn original_passive_heal_probability_and_particle_bounds(){
 assert!(roll(0.));assert!(roll(0.002499));
 assert!(!roll(0.0025));assert!(!roll(-0.01));assert!(!roll(f32::NAN));
 assert!(eligible(19.9,20.));assert!(!eligible(20.,20.));assert!(!eligible(0.,20.));
 assert!(!eligible(-1.,20.));assert!(!eligible(f32::NAN,20.));assert!(!eligible(1.,f32::INFINITY));
 assert_eq!([0,1,2,3].map(count),[7,8,9,9]);
}
