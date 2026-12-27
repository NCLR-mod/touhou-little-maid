// Insert into main inventory using the transactional item-place API.
use mod_api::*;
pub fn give(host:&mut dyn ServerHost,tx:&Transaction,uuid:u128,stack:&ItemStack)->Result<(),()>{
 let resource=ItemResource::of(stack);let mut left=stack.count();
 // Merge first, then fill empty slots.
 for empty in [false,true] {
  for slot in 0..36 {
   let place=ItemPlace::PlayerSlot{player:uuid,slot};
   if place.stack(host).is_none()!=empty{continue}
   let n=place.insert(host,tx,&resource,left);
   left=left.saturating_sub(n);
   if left==0{return Ok(())}
  }
 }
 Err(())
}
