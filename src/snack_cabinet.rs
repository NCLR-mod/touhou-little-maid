//! Source BlockSnackCabinet: native 27-slot barrel template, horizontal
//! placement, the glass-top state from real neighbor tags, and top BlockItem
//! passthrough. Let the engine own the container, persistence, comparator,
//! locks, viewers, content drops and normal menu. Never shadow its inventory.
use mod_api::*;
pub const ID:&str="touhou_little_maid:snack_cabinet";
const HALF:&str="touhou_little_maid:snack_cabinet_half";
const FULL:&str="touhou_little_maid:snack_cabinet_full";
fn face_from_yaw(yaw:f32)->&'static str{
 if !yaw.is_finite(){return "north"}
 // Minecraft Direction.fromYRot, opposite to the player.
 match ((yaw.rem_euclid(360.)/90.+0.5).floor() as i32).rem_euclid(4){
  0=>"north",1=>"east",2=>"south",_=>"west"
 }
}
fn topper(half:bool,full:bool)->&'static str{if half{"2"}else if full{"1"}else{"0"}}
fn from_above(l:&dyn LevelHost,above:BlockState)->&'static str{
 let key=above.block();
 topper(l.block_in_tag(key,HALF)==Some(true),
        l.state_block(above)==Some("minecraft:cake")||l.block_in_tag(key,FULL)==Some(true))
}
pub struct SnackCabinet;
#[mod_api::horizon_part]
impl BlockPart for SnackCabinet{
 fn state_for_placement(&self,l:&dyn LevelHost,e:&mut StateForPlacementEvent<'_>)->Option<Option<BlockState>>{
  let p=e.context.pos;
  let t=l.block_state([p.x,p.y.saturating_add(1),p.z]).map_or("0",|s|from_above(l,s));
  Some(l.state_with_property(e.state,"facing",face_from_yaw(e.context.yaw))
   .and_then(|s|l.state_with_property(s,"type",t)))
 }
 fn update_shape(&self,l:&mut dyn LevelTicksHost,e:&mut UpdateShapeEvent)->Option<BlockState>{
  if e.direction!=Direction::Up{return None}
  let t=from_above(l,e.neighbour);
  // Also clear the cover on removal; never replace the block identity.
  l.state_with_property(e.state,"type",t)
 }
 fn use_item_on(&self,h:&mut dyn ServerHost,e:&mut UseItemOnEvent<'_>)->Option<InteractionResult>{
  if e.click.hit.face==[0,1,0]&&e.click.stack.is_some_and(|s|h.item_block(s.item()).is_some()){
   return Some(InteractionResult::Pass)
  }
  None
 }
}
#[test]fn source_horizontal_facing(){
 assert_eq!(face_from_yaw(0.),"north");assert_eq!(face_from_yaw(90.),"east");
 assert_eq!(face_from_yaw(180.),"south");assert_eq!(face_from_yaw(270.),"west");
 assert_eq!(face_from_yaw(-45.),"north");assert_eq!(face_from_yaw(-46.),"west");
 assert_eq!(face_from_yaw(f32::NAN),"north");
}
#[test]fn source_topper_priority_and_clear(){
 assert_eq!(topper(false,false),"0");assert_eq!(topper(false,true),"1");
 assert_eq!(topper(true,false),"2");assert_eq!(topper(true,true),"2");
}
