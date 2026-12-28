//! Original exploration rewards. NCLR's data-load hook only appends supported
//! original pools to actual matching vanilla chest/fishing loot tables, leaving
//! all existing vanilla/pack pools and random-sequence IDs untouched.
use mod_api::*;
mod pools { include!("original_loot_pools.rs"); }
fn nested_trial(id:&str)->bool{matches!(id,
 "minecraft:chests/trial_chambers/reward_common"|"minecraft:chests/trial_chambers/reward_rare"|"minecraft:chests/trial_chambers/reward_unique"|
 "minecraft:chests/trial_chambers/reward_ominous_common"|"minecraft:chests/trial_chambers/reward_ominous_rare"|"minecraft:chests/trial_chambers/reward_ominous_unique")}
pub fn modify(event:&mut LootTableLoadEvent<'_>){
 let id=event.id;
 let chest=id.starts_with("minecraft:chests/")&&event.table.get("type").and_then(|v|v.as_str())==Some("minecraft:chest")&&!nested_trial(id);
 let fishing=id=="minecraft:gameplay/fishing/junk"&&event.table.get("type").and_then(|v|v.as_str())==Some("minecraft:fishing");
 if !chest&&!fishing{return}
 let Some(existing)=event.table.get_mut("pools").and_then(|v|v.as_array_mut())else{return};
 let general=if chest{pools::POWER}else{&[]};
 for text in general.iter().chain(pools::special(id)){
  if let Ok(pool)=text.parse(){if !existing.contains(&pool){existing.push(pool);}}
 }
}
#[test]fn original_chest_pool_idempotence_and_existing_preservation(){
 let mut table=r#"{"type":"minecraft:chest","pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:iron_ingot"}]}],"random_sequence":"minecraft:chests/ancient_city"}"#.parse().unwrap();
 let mut e=LootTableLoadEvent{id:"minecraft:chests/ancient_city",table:&mut table};modify(&mut e);modify(&mut e);
 let p=e.table["pools"].as_array().unwrap();assert_eq!(p.len(),3);assert_eq!(p[0]["entries"][0]["name"].as_str(),Some("minecraft:iron_ingot"));assert_eq!(p[2]["entries"][1]["weight"].as_i64(),Some(9));assert_eq!(e.table["random_sequence"].as_str(),Some("minecraft:chests/ancient_city"));
}
#[test]fn fishing_and_leaf_tables_do_not_double_reward(){
 let mut table=r#"{"type":"minecraft:fishing","pools":[]}"#.parse().unwrap();let mut e=LootTableLoadEvent{id:"minecraft:gameplay/fishing/junk",table:&mut table};modify(&mut e);assert_eq!(e.table["pools"].as_array().unwrap().len(),1);assert_eq!(e.table["pools"][0]["entries"][1]["weight"].as_i64(),Some(9));
 let mut table=r#"{"type":"minecraft:chest","pools":[]}"#.parse().unwrap();let mut e=LootTableLoadEvent{id:"minecraft:chests/trial_chambers/reward_common",table:&mut table};modify(&mut e);assert!(e.table["pools"].as_array().unwrap().is_empty());
}
