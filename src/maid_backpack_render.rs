//! Original equipped backpack meshes. Only the visual kind and native UUID
//! are synchronized; storage/contents stay server-authoritative.
use mod_api::*;
use std::sync::Mutex;
use std::collections::{HashMap,HashSet};
const NAMES:[&str;7]=["small_backpack","middle_backpack","big_backpack","crafting_table_backpack","furnace_backpack","tank_backpack","ender_chest_backpack"];
const ITEMS:[&str;7]=["maid_backpack_small","maid_backpack_middle","maid_backpack_big","crafting_table_backpack","furnace_backpack","tank_backpack","ender_chest_backpack"];
fn kind(id:&str)->u8{
 id.strip_prefix("touhou_little_maid:").and_then(|n|ITEMS.iter().position(|v|*v==n)).map_or(0,|i|i as u8+1)
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Default)]
struct Visual{uuid:u128,kind:u8,shown:bool}
fn encode(v:&Visual)->Result<Compound,AttachmentError>{
 if v.uuid==0||v.kind>7||v.kind==0&&v.shown{return Err(AttachmentError::Encode)}
 Ok([("uuid".into(),Tag::String(v.uuid.to_string().as_str().into())),("kind".into(),Tag::Byte(v.kind as i8)),("shown".into(),Tag::Byte(i8::from(v.shown)))].into())
}
fn decode(d:&Compound)->Result<Visual,AttachmentError>{
 let uuid=super::maid_items::str_tag(d,"uuid").and_then(|s|s.parse::<u128>().ok()).filter(|v|*v!=0).ok_or(AttachmentError::Decode)?;
 let kind=match d.get(&"kind".into()){Some(Tag::Byte(v)) if (0..=7).contains(v)=>*v as u8,_=>return Err(AttachmentError::Decode)};
 let shown=match d.get(&"shown".into()){Some(Tag::Byte(0))=>false,Some(Tag::Byte(1)) if kind>0=>true,_=>return Err(AttachmentError::Decode)};
 Ok(Visual{uuid,kind,shown})
}
static VISUAL:AttachmentType<Visual>=AttachmentType{
 namespace:"touhou_little_maid",name:"backpack_visual_v1",default:Visual::default,copy_on_death:false,sync:true,
 codec:Some(AttachmentCodec{encode,decode})
};
fn visible(kind:u8,configured:bool,invisible:Option<bool>)->bool{kind>0&&configured&&invisible==Some(false)}
fn update(h:&mut dyn ServerHost,e:EntityRef,kind:u8){
 let Some(uuid)=e.uuid(h).filter(|v|*v!=0)else{return};
 let configured=super::maid_subconfig::read(h,e.id()).is_ok_and(|v|v.backpack);
 let shown=visible(kind,configured,e.is_invisible(h));
 let v=Visual{uuid,kind,shown};
 let holder=Holder::Entity(e.id());
 if VISUAL.get_existing(h,holder).ok().flatten()!=Some(v){let _=VISUAL.set(h,holder,v);}
}
// Called only after an authoritative successful storage write.
pub fn equipped(h:&mut dyn ServerHost,holder:Holder,item:Option<&ItemStack>,back:Option<&ItemStack>){
 let Holder::Entity(id)=holder else{return};
 let Some(e)=h.entity(id)else{return};
 let kind=item.map_or(0,|s|kind(&s.item().id(h)));
 update(h,e,kind);
 update_back(h,e,kind,back);
}
pub fn reload(h:&mut dyn ServerHost,e:EntityRef){
 let Ok(data)=super::maid_inventory::storage(h,e.id())else{return};
 let item=super::maid_inventory::peek(&data,super::maid_inventory::PACK_INDEX);
 let back=super::maid_inventory::peek(&data,BACK_ITEM_SLOT);
 equipped(h,Holder::Entity(e.id()),item.as_ref(),back.as_ref());
}
// Refresh only the small visual record, not the private bag on every tick.
pub fn visibility(h:&mut dyn ServerHost,e:EntityRef){
 if let Some(v)=VISUAL.get_existing(h,Holder::Entity(e.id())).ok().flatten().filter(|v|Some(v.uuid)==e.uuid(h)){
  if v.kind>0{update(h,e,v.kind);}
  let (enabled,pack)=back_flags(h,e,v.kind);
  if BACK.get_existing(h,Holder::Entity(e.id())).ok().flatten().is_none_or(|b|Some(b.uuid)!=e.uuid(h)||b.enabled!=enabled||b.pack!=pack){reload(h,e);}
 }else{reload(h,e);}
}
static MODELS:Mutex<[Option<ModelRef>;7]>=Mutex::new([None;7]);
static CLIENT:Mutex<Option<HashMap<u32,u8>>>=Mutex::new(None);
pub fn models()->impl Iterator<Item=String>{NAMES.iter().map(|n|format!("touhou_little_maid:backpack/{n}"))}
pub fn refresh(h:&dyn ClientHost){
 *MODELS.lock().unwrap_or_else(|e|e.into_inner())=std::array::from_fn(|i|Identifier::parse_namespaced(&format!("touhou_little_maid:backpack/{}",NAMES[i])).and_then(|n|h.render_assets().model(&n).ok()));
 clear();
}
pub fn clear(){CLIENT.lock().unwrap_or_else(|e|e.into_inner()).take();BACK_CLIENT.lock().unwrap_or_else(|e|e.into_inner()).take();}
fn client_kind(v:Visual,uuid:u128)->Option<u8>{(uuid!=0&&v.uuid==uuid&&v.shown&&(1..=7).contains(&v.kind)).then_some(v.kind)}
pub fn client_tick(h:&mut dyn ClientHost,seen:&HashSet<u32>){
 let mut next=HashMap::new();let mut back=HashMap::new();
 for &id in seen{
  let Some(e)=h.entity(id)else{continue};
  let Some(uuid)=e.known_uuid(h)else{continue};
  if let Some(k)=VISUAL.get_existing(h,Holder::Entity(id)).ok().flatten().and_then(|v|client_kind(v,uuid)){next.insert(id,k);}
  if let Some(v)=BACK.get_existing(h,Holder::Entity(id)).ok().flatten().filter(|v|v.uuid==uuid&&v.enabled){
   if let Some(stack)=v.stack.as_ref().and_then(|n|ItemStack::from_nbt(h,n)){if eligible(h,&stack){back.insert(id,(v.pack,stack));}}
  }
 }
 *CLIENT.lock().unwrap_or_else(|e|e.into_inner())=Some(next);
 *BACK_CLIENT.lock().unwrap_or_else(|e|e.into_inner())=Some(back);
}
pub fn model(e:&EntityRenderState)->Option<ModelRef>{
 // Sleeping maids never render the backpack (original layer).
 if e.living.is_none_or(|l|l.pose==Pose::Sleeping){return None}
 let k=*CLIENT.lock().unwrap_or_else(|e|e.into_inner()).as_ref()?.get(&e.id)?;
 MODELS.lock().unwrap_or_else(|e|e.into_inner())[usize::from(k)-1]
}
pub fn draw(model:ModelRef,d:&mut dyn BlockEntityDrawContext){
 // WineFox's rig uses 1/24 block per source unit; anchor to its actual
 // upper-body joint, away from the torso back face. Same original 1.01
 // expansion prevents coincident surfaces. iPad positioning still to verify.
 d.push();d.translate([0.,-0.34,-0.16]);d.scale([1.01;3]);let _=d.model(model,0xffffffff);d.pop();
}
// Original MaidBackpackHandler.BACKPACK_ITEM_SLOT = 5 (zero-based).
pub const BACK_ITEM_SLOT:usize=5;
#[derive(Clone,Debug,Default,PartialEq)]
struct BackVisual{uuid:u128,enabled:bool,pack:u8,stack:Option<Compound>}
fn encode_back(v:&BackVisual)->Result<Compound,AttachmentError>{
 if v.uuid==0||v.pack>7||(!v.enabled&&v.stack.is_some()){return Err(AttachmentError::Encode)}
 let mut d:Compound=[("uuid".into(),Tag::String(v.uuid.to_string().as_str().into())),("enabled".into(),Tag::Byte(i8::from(v.enabled))),("pack".into(),Tag::Byte(v.pack as i8))].into();
 if let Some(s)=v.stack.as_ref(){d.insert("stack".into(),Tag::Compound(s.clone()));}Ok(d)
}
fn decode_back(d:&Compound)->Result<BackVisual,AttachmentError>{
 let uuid=super::maid_items::str_tag(d,"uuid").and_then(|s|s.parse::<u128>().ok()).filter(|v|*v!=0).ok_or(AttachmentError::Decode)?;
 let enabled=match d.get(&"enabled".into()){Some(Tag::Byte(0))=>false,Some(Tag::Byte(1))=>true,_=>return Err(AttachmentError::Decode)};
 let pack=match d.get(&"pack".into()){Some(Tag::Byte(v)) if (0..=7).contains(v)=>*v as u8,_=>return Err(AttachmentError::Decode)};
 let stack=match d.get(&"stack".into()){None=>None,Some(Tag::Compound(s)) if enabled=>Some(s.clone()),_=>return Err(AttachmentError::Decode)};
 Ok(BackVisual{uuid,enabled,pack,stack})
}
static BACK:AttachmentType<BackVisual>=AttachmentType{namespace:"touhou_little_maid",name:"back_item_visual_v1",default:BackVisual::default,copy_on_death:false,sync:true,codec:Some(AttachmentCodec{encode:encode_back,decode:decode_back})};
fn eligible(h:&dyn Host,s:&ItemStack)->bool{
 if s.count()==0{return false}
 // Java Vanishable marker is not exported. Prefer native modern vanishing
 // enchantable tag; use positive max-damage as the conservative fallback.
 if let Some(tag)=Identifier::parse_namespaced("minecraft:enchantable/vanishing").and_then(|i|h.tags().key(&i)){
  if let Some(v)=h.tags().is_in_tag(s.item(),tag){return v}
 }
 matches!(ComponentId::new("minecraft:max_damage").and_then(|k|ItemResource::of(s).value(h,&k)),Some(Tag::Int(n)) if n>0)
}
fn back_flags(h:&mut dyn ServerHost,e:EntityRef,k:u8)->(bool,u8){
 let Ok(c)=super::maid_subconfig::read(h,e.id())else{return (false,0)};
 let vis=e.is_invisible(h)==Some(false);
 (c.back_item&&vis,if c.backpack&&vis{k}else{0})
}
fn update_back(h:&mut dyn ServerHost,e:EntityRef,k:u8,s:Option<&ItemStack>){
 let Some(uuid)=e.uuid(h).filter(|v|*v!=0)else{return};
 let (enabled,pack)=back_flags(h,e,k);
 let stack=if enabled{s.filter(|s|eligible(h,s)).and_then(|s|ItemResource::of(s).to_stack(1)).and_then(|s|s.to_nbt(h))}else{None};
 let v=BackVisual{uuid,enabled,pack,stack};let holder=Holder::Entity(e.id());
 if BACK.get_existing(h,holder).ok().flatten().as_ref()!=Some(&v){let _=BACK.set(h,holder,v);}
}
static BACK_CLIENT:Mutex<Option<HashMap<u32,(u8,ItemStack)>>>=Mutex::new(None);
pub fn back_item(e:&EntityRenderState)->Option<(u8,ItemStack)>{
 if e.living.is_none_or(|l|l.pose==Pose::Sleeping){return None}
 BACK_CLIENT.lock().unwrap_or_else(|e|e.into_inner()).as_ref()?.get(&e.id).cloned()
}
// Source per-backpack offsets; convert relative to empty backpack (y=.625,z=.2)
// to WineFox's 2/3-scale torso space. Preserve middle/tank source -7.5 degrees.
fn back_offset(pack:u8)->(f32,f32,f32){
 match pack{1=>(0.625,-0.05,0.),2|6=>(0.625,-0.25,-7.5),3=>(0.25,-0.25,0.),4|5|7=>(0.625,0.25,0.),_=>(0.625,0.2,0.)}
}
pub fn draw_back(back:&(u8,ItemStack),d:&mut dyn BlockEntityDrawContext){
 let(y,z,rot)=back_offset(back.0);
 d.push();d.translate([0.,-0.18+(y-0.625)*2./3.,-0.21+(z-0.2)*2./3.]);
 d.rotate_about([0.,0.,1.],180.,[0.;3]);d.rotate_about([1.,0.,0.],180.+rot,[0.;3]);d.scale([0.667;3]);
 let _=d.item(&back.1,ItemDisplayContext::Fixed,None,0);d.pop();
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn original_back_item_slot_offsets_and_private_hidden_state(){
  assert_eq!(BACK_ITEM_SLOT,5);assert_eq!(super::super::maid_inventory::bag_index(5),5);
  assert_eq!(back_offset(0),(0.625,0.2,0.));assert_eq!(back_offset(3),(0.25,-0.25,0.));assert_eq!(back_offset(2),back_offset(6));
  let mut a=Attachments::default();let holder=Holder::Entity(12);let v=BackVisual{uuid:77,enabled:true,pack:2,stack:Some(Compound::new())};
  BACK.set(&mut a,holder,v.clone()).unwrap();let mut a=Attachments::from_nbt(a.to_nbt());assert_eq!(BACK.get_existing(&mut a,holder).unwrap(),Some(v.clone()));
  assert!(encode_back(&BackVisual{enabled:false,..v.clone()}).is_err());assert!(encode_back(&BackVisual{pack:8,..v.clone()}).is_err());
  let hidden=BackVisual{enabled:false,stack:None,..v};assert!(!encode_back(&hidden).unwrap().contains_key(&"stack".into()));
 }
 #[test]fn exact_registered_rows_and_visibility(){
  for(i,item)in ITEMS.iter().enumerate(){assert_eq!(kind(&format!("touhou_little_maid:{item}")),i as u8+1);}
  assert_eq!(kind("minecraft:maid_backpack_small"),0);assert_eq!(kind("touhou_little_maid:unknown"),0);
  for k in 0..=7{assert_eq!(visible(k,true,Some(false)),k>0);assert!(!visible(k,false,Some(false)));assert!(!visible(k,true,Some(true)));assert!(!visible(k,true,None));}
 }
 #[test]fn visual_attachment_is_uuid_bound_and_has_no_inventory(){
  let mut a=Attachments::default();let holder=Holder::Entity(4);let v=Visual{uuid:88,kind:3,shown:true};
  VISUAL.set(&mut a,holder,v).unwrap();let mut a=Attachments::from_nbt(a.to_nbt());assert_eq!(VISUAL.get_existing(&mut a,holder).unwrap(),Some(v));
  assert_eq!(client_kind(v,88),Some(3));assert_eq!(client_kind(v,89),None);
  assert!(encode(&Visual{uuid:0,..v}).is_err());assert!(encode(&Visual{kind:8,..v}).is_err());assert!(encode(&Visual{kind:0,..v}).is_err());
  assert_eq!(client_kind(Visual{shown:false,..v},88),None);assert_eq!(encode(&v).unwrap().len(),3);
 }
}
