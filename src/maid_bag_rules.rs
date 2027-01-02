//! Original MaidConfig.MaidBackpackBlackList (empty by default) and
//! MaidBackpackHandler.isItemValid. Only new local bag insertions are gated.
use mod_api::*;
use std::{collections::BTreeSet,sync::Mutex};
const ID:&str="touhou_little_maid";
const FILE:&str="touhou_little_maid-server.toml";
const DEFAULT:&str="# Touhou Little Maid / NCLR server settings\n# Exact item IDs; these items cannot enter maid backpacks.\nMaidBackpackBlackList = []\n";
static BLACKLIST:Mutex<BTreeSet<String>>=Mutex::new(BTreeSet::new());
fn parse(text:&str)->Option<BTreeSet<String>>{
 if text.len()>32768{return None}
 let clean=text.trim_start_matches('\u{feff}').lines().map(|l|l.split('#').next().unwrap_or("").trim()).collect::<Vec<_>>().join("\n");
 let clean=clean.trim();
 if clean.is_empty(){return Some(BTreeSet::new())}
 let (key,list)=clean.split_once('=')?;
 if key.trim()!="MaidBackpackBlackList"{return None}
 let raw=list.trim().strip_prefix('[')?.strip_suffix(']')?.trim();
 let mut ids=BTreeSet::new();
 if raw.is_empty(){return Some(ids)}
 let last=raw.matches(',').count();
 for (i,part) in raw.split(',').enumerate(){
  let token=part.trim();
  if token.is_empty(){if i>0&&raw.ends_with(',')&&i==last{break}else{return None}}
  if i>=256{return None}
  let name=token.strip_prefix('"')?.strip_suffix('"')?;
  if name.len()>128||!name.contains(':')||!name.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||matches!(b,b'_'|b'-'|b'.'|b'/'|b':'))||Identifier::parse_namespaced(name).is_none(){return None}
  ids.insert(name.to_owned());
 }
 Some(ids)
}
fn known_allowed(blacklist:&BTreeSet<String>,id:&str)->bool{
 // No direct native fit query. Keep the known vanilla default rule; do not
 // infer third-party ItemPart overrides from a modded item name.
 !blacklist.contains(id)&&!(id=="minecraft:shulker_box"||id.starts_with("minecraft:")&&id.ends_with("_shulker_box"))
}
pub(crate) fn allows(h:&dyn Host,stack:&ItemStack)->bool{
 let id=stack.item().id(h);
 known_allowed(&BLACKLIST.lock().unwrap_or_else(|e|e.into_inner()),&id)
}
pub fn register(event:&mut RegisterConfigsEvent<'_>){event.configs.push(Config::new(ID,ConfigKind::Server,DEFAULT));}
#[derive(Clone,Copy)]
enum Event{Load,Reload,Unload}
fn next(current:&BTreeSet<String>,id:&str,kind:ConfigKind,file:&str,text:&str,event:Event)->BTreeSet<String>{
 if id!=ID||kind!=ConfigKind::Server||file!=FILE{return current.clone()}
 match event{Event::Load=>parse(text).unwrap_or_default(),Event::Reload=>parse(text).unwrap_or_else(||current.clone()),Event::Unload=>BTreeSet::new()}
}
fn apply(c:&ConfigFile,event:Event){
 if c.mod_id!=ID||c.kind!=ConfigKind::Server||c.file!=FILE{return}
 let mut state=BLACKLIST.lock().unwrap_or_else(|e|e.into_inner());
 *state=next(&state,&c.mod_id,c.kind,&c.file,&c.text,event);
}
pub fn load(c:&ConfigFile){apply(c,Event::Load)}
pub fn reload(c:&ConfigFile){apply(c,Event::Reload)}
pub fn unload(c:&ConfigFile){apply(c,Event::Unload)}
#[test]fn original_default_and_exact_list_lifecycle(){
 assert_eq!(parse(DEFAULT),Some(BTreeSet::new()));
 let p=parse("MaidBackpackBlackList = [\n \"minecraft:stone\", # comment\n \"example:part/item\",\n]").unwrap();
 assert!(!known_allowed(&p,"minecraft:stone"));assert!(known_allowed(&p,"minecraft:stone_bricks"));assert!(!known_allowed(&p,"example:part/item"));
 assert!(!known_allowed(&p,"minecraft:shulker_box"));assert!(!known_allowed(&p,"minecraft:purple_shulker_box"));assert!(known_allowed(&p,"example:purple_shulker_box"));
 for bad in ["MaidBackpackBlackList=[1]","MaidBackpackBlackList=[\"bad\"]","MaidBackpackBlackList=[,\"minecraft:stone\"]","MaidBackpackBlackList=[\"minecraft:stone\",,]","MaidBackpackBlackList=[\"minecraft:stone\"]\nMaidBackpackBlackList=[]","Other=[]"]{assert!(parse(bad).is_none(),"{bad}")}
 assert_eq!(next(&p,ID,ConfigKind::Server,FILE,"bad",Event::Reload),p);
 assert_eq!(next(&p,ID,ConfigKind::Server,FILE,"bad",Event::Load),BTreeSet::new());
 assert_eq!(next(&p,ID,ConfigKind::Server,FILE,"",Event::Unload),BTreeSet::new());
 assert_eq!(next(&p,"other",ConfigKind::Server,FILE,"",Event::Unload),p);
}
