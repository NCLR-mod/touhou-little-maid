//! Source MaidConfigManager: persisted per-maid settings transported in photos/slabs.
//! No inert navigation controls.
use mod_api::*;
use super::{maid_experience_plan::PickType, maid_inventory as inv};

pub const VIEW:usize=5; // 4 is the retired skin picker.
// Reserved mode=2 commands on SIT; normal view never uses this slot in that mode.
pub const COMMAND_SLOT:usize=inv::SIT;
pub const OPEN:u8=7;
pub const CLOSE:u8=8;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]pub enum Wire{Open,Close,Change(Change)}
pub fn wire(view:usize,mode:i32,slot:usize,button:i32)->Option<Wire>{
 if mode!=2||slot!=COMMAND_SLOT{return None}
 match (view,button){(0,7)=>Some(Wire::Open),(VIEW,8)=>Some(Wire::Close),(VIEW,b)=>command(b).map(Wire::Change),_=>None}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Config { pub chat:bool, pub sound:u8, pub backpack:bool, pub back_item:bool }
impl Default for Config { fn default()->Self{Self{chat:true,sound:10,backpack:true,back_item:true}} }
fn encode(v:&Config)->Result<Compound,AttachmentError>{
 if v.sound>10{return Err(AttachmentError::Encode)}
 Ok([("chat".into(),Tag::Byte(i8::from(v.chat))),("sound".into(),Tag::Byte(v.sound as i8)),("backpack".into(),Tag::Byte(i8::from(v.backpack))),("back_item".into(),Tag::Byte(i8::from(v.back_item)))].into())
}
fn decode(d:&Compound)->Result<Config,AttachmentError>{
 let chat=match d.get(&"chat".into()){Some(Tag::Byte(0))=>false,Some(Tag::Byte(1))=>true,_=>return Err(AttachmentError::Decode)};
 let sound=match d.get(&"sound".into()){Some(Tag::Byte(v)) if (0..=10).contains(v)=>*v as u8,_=>return Err(AttachmentError::Decode)};
 let backpack=match d.get(&"backpack".into()){None|Some(Tag::Byte(1))=>true,Some(Tag::Byte(0))=>false,_=>return Err(AttachmentError::Decode)};
 let back_item=match d.get(&"back_item".into()){None|Some(Tag::Byte(1))=>true,Some(Tag::Byte(0))=>false,_=>return Err(AttachmentError::Decode)};
 Ok(Config{chat,sound,backpack,back_item})
}
static SAVE:AttachmentType<Config>=AttachmentType{
 namespace:"touhou_little_maid",name:"maid_subconfig_v1",default:Config::default,
 codec:Some(AttachmentCodec{encode,decode}),copy_on_death:false,sync:false,
};
pub fn read(h:&mut dyn ServerHost,id:u32)->Result<Config,AttachmentError>{
 Ok(SAVE.get_existing(h,Holder::Entity(id))?.unwrap_or_default())
}
pub fn portable_save(h:&mut dyn ServerHost,id:u32)->Result<Option<Compound>,AttachmentError>{
 SAVE.get_existing(h,Holder::Entity(id))?.as_ref().map(encode).transpose()
}
pub fn portable_load(h:&mut dyn ServerHost,id:u32,d:&Compound)->Result<(),AttachmentError>{
 SAVE.set(h,Holder::Entity(id),decode(d)?)?;if let Some(e)=h.entity(id){super::maid_backpack_render::visibility(h,e);}Ok(())
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Change{Chat,SoundDown,SoundUp,PickPrevious,PickNext,Backpack,BackItem}
pub fn command(button:i32)->Option<Change>{
 Some(match button{0=>Change::Chat,1=>Change::SoundDown,2=>Change::SoundUp,3=>Change::PickPrevious,4=>Change::PickNext,5=>Change::Backpack,6=>Change::BackItem,_=>return None})
}
fn changed(mut v:Config,c:Change)->Config{
 match c{Change::Chat=>v.chat=!v.chat,Change::SoundDown=>v.sound=v.sound.saturating_sub(1),Change::SoundUp=>v.sound=(v.sound+1).min(10),Change::Backpack=>v.backpack=!v.backpack,Change::BackItem=>v.back_item=!v.back_item,_=>{}}
 v
}
pub fn apply(h:&mut dyn ServerHost,e:EntityRef,c:Change)->Result<(),AttachmentError>{
 match c {
  Change::PickPrevious|Change::PickNext=>{
   let current=inv::pickup_mode(h,e.id()).ok_or(AttachmentError::Decode)?;
   let next=current.next(c==Change::PickPrevious);
   inv::PICKUP_TYPE.set(h,Holder::Entity(e.id()),next.encode())?;
   super::maid_pickup::forget(e.id());
  },
  _=>{
   let old=read(h,e.id())?;let next=changed(old,c);
   if old!=next{SAVE.set(h,Holder::Entity(e.id()),next)?;}
   if !next.chat{super::speech::clear_bubble(h,e);}
   if old.backpack!=next.backpack||old.back_item!=next.back_item{super::maid_backpack_render::visibility(h,e);}
  }
 }
 Ok(())
}
pub fn sound_allowed(freq:u8,sample:u32,test:bool)->bool{
 // Source probability (not volume), test playback bypasses frequency.
 test||freq>=10||(freq>0&&sample%10_000<u32::from(freq)*1_000)
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn source_defaults_and_exact_ten_percent_steps(){
  assert_eq!(Config::default(),Config{chat:true,sound:10,backpack:true,back_item:true});
  let mut c=Config::default();
  for n in (0..10).rev(){c=changed(c,Change::SoundDown);assert_eq!(c.sound,n);}
  assert_eq!(changed(c,Change::SoundDown),c);
  for n in 1..=10{c=changed(c,Change::SoundUp);assert_eq!(c.sound,n);}
  assert_eq!(changed(c,Change::SoundUp),c);
  assert_eq!(changed(c,Change::Chat),Config{chat:false,sound:10,backpack:true,back_item:true});
 }
 #[test]fn actual_typed_config_roundtrip_and_bad_data(){
  let mut a=Attachments::default();let holder=Holder::Entity(4);
  assert_eq!(SAVE.get_existing(&mut a,holder).unwrap(),None);
  let c=Config{chat:false,sound:3,backpack:false,back_item:false};SAVE.set(&mut a,holder,c).unwrap();
  let stored=a.to_nbt();a=Attachments::from_nbt(stored);
  assert_eq!(SAVE.get_existing(&mut a,holder).unwrap(),Some(c));
  assert_eq!(decode(&encode(&c).unwrap()),Ok(c));
  let mut legacy=encode(&c).unwrap();legacy.remove(&"backpack".into());legacy.remove(&"back_item".into());assert!(decode(&legacy).unwrap().backpack&&decode(&legacy).unwrap().back_item);assert!(changed(c,Change::BackItem).back_item);assert!(!changed(c,Change::Backpack).back_item);
  assert_eq!(changed(c,Change::Backpack).backpack,true);legacy.insert("backpack".into(),Tag::Byte(2));assert!(decode(&legacy).is_err());
  assert!(decode(&[("chat".into(),Tag::Byte(2)),("sound".into(),Tag::Byte(3))].into()).is_err());
  assert!(decode(&[("chat".into(),Tag::Byte(1)),("sound".into(),Tag::Byte(11))].into()).is_err());
  assert!(encode(&Config{chat:true,sound:11,backpack:true,back_item:true}).is_err());
 }
 #[test]fn probability_and_test_playback_preserve_volume_semantics(){
  for f in 0..=10{
   assert_eq!((0..10_000).filter(|s|sound_allowed(f,*s,false)).count(),f as usize*1000);
   assert!(sound_allowed(f,9999,true));
  }
  for b in 0..=6{assert!(command(b).is_some())}
  for b in [-1,7,8,99]{assert!(command(b).is_none())}
  assert_eq!(PickType::All.next(true),PickType::Experience);
  assert_eq!(PickType::All.next(false),PickType::Items);
 }
 #[test] fn delayed_config_wire_cannot_change_normal_inventory_or_other_modes(){
  assert_eq!(wire(0,2,COMMAND_SLOT,7),Some(Wire::Open));
  assert_eq!(wire(VIEW,2,COMMAND_SLOT,8),Some(Wire::Close));
  for b in 0..=6 {
   assert!(matches!(wire(VIEW,2,COMMAND_SLOT,b),Some(Wire::Change(_))));
   for view in [0,1,2,3,4] {assert_eq!(wire(view,2,COMMAND_SLOT,b),None);}
  }
  assert_eq!(wire(VIEW,0,COMMAND_SLOT,0),None);
  assert_eq!(wire(VIEW,2,inv::STAND_SLOT,0),None);
  assert_eq!(wire(0,2,COMMAND_SLOT,8),None);
 }
}
