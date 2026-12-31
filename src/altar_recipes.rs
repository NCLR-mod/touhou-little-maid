//! Vanilla-equivalent ingredients and exact costs for already functional registered outputs.
//! Original TartaricAcid 1.20 data recipe behavior, translated to native item IDs.
const RECIPES:&[(&str,i32,&[&str])]=&[
    ("maid_beacon",20,&["#planks","minecraft:red_dye","#planks","minecraft:obsidian","minecraft:diamond","minecraft:obsidian"]),
    ("maid_bed",20,&["minecraft:pink_wool","minecraft:pink_wool","minecraft:pink_wool","#planks","#planks","#planks"]),
    ("snack_cabinet",10,&["minecraft:barrel","#planks","#planks","#planks","#glass_panes","#glass_panes"]),
    ("scarecrow",20,&["minecraft:hay_block","minecraft:hay_block","minecraft:granite","minecraft:granite","minecraft:redstone","minecraft:redstone"]),
    ("bookshelf",10,&["#planks","#planks","#planks","#planks","minecraft:book","minecraft:diamond"]),
    ("camera",20,&["minecraft:quartz_block","minecraft:quartz_block","minecraft:quartz_block","minecraft:quartz_block","minecraft:obsidian","minecraft:obsidian"]),
    ("computer",10,&["#planks","#planks","#planks","minecraft:note_block","minecraft:lever","minecraft:diamond"]),
    ("crafting_table_backpack",20,&["touhou_little_maid:maid_backpack_middle","minecraft:crafting_table"]),
    ("drown_protect_bauble",20,&["minecraft:nether_wart","minecraft:lime_dye","#fishes","#fishes","#fishes","#fishes"]),
    ("ender_chest_backpack",20,&["touhou_little_maid:maid_backpack_middle","minecraft:ender_chest"]),
    ("explosion_protect_bauble",20,&["minecraft:nether_wart","minecraft:orange_dye","minecraft:obsidian","minecraft:obsidian","minecraft:obsidian","minecraft:obsidian"]),
    ("picnic_basket",20,&["#wooden_chest","minecraft:bamboo","minecraft:bamboo","minecraft:bamboo","minecraft:bamboo","#wool_carpets"]),
    ("gomoku",10,&["#planks","#planks","#planks","minecraft:black_dye","minecraft:white_dye","minecraft:diamond"]),
    ("extinguisher",20,&["minecraft:clay_ball","minecraft:clay_ball","minecraft:clay_ball","minecraft:clay_ball","minecraft:iron_ingot","minecraft:red_dye"]),
    ("fall_protect_bauble",20,&["minecraft:nether_wart","minecraft:yellow_dye","minecraft:feather","minecraft:feather","minecraft:feather","minecraft:feather"]),
    ("fire_protect_bauble",20,&["minecraft:nether_wart","minecraft:red_dye","minecraft:blaze_powder","minecraft:blaze_powder","minecraft:blaze_powder","minecraft:blaze_powder"]),
    ("furnace_backpack",20,&["touhou_little_maid:maid_backpack_middle","minecraft:furnace"]),
    ("hakurei_gohei",15,&["minecraft:stick","minecraft:stick","minecraft:stick","minecraft:paper","minecraft:paper","minecraft:paper"]),
    ("item_magnet_bauble",20,&["minecraft:redstone","minecraft:redstone","minecraft:redstone","minecraft:iron_ingot","minecraft:iron_ingot","minecraft:iron_ingot"]),
    ("kappa_compass",10,&["minecraft:obsidian","minecraft:obsidian","minecraft:obsidian","minecraft:cyan_dye","minecraft:redstone","minecraft:redstone"]),
    ("keyboard",10,&["#planks","#planks","#planks","#planks","minecraft:note_block","minecraft:diamond"]),
    ("magic_protect_bauble",20,&["minecraft:nether_wart","minecraft:cyan_dye","minecraft:sugar","minecraft:sugar","minecraft:sugar","minecraft:sugar"]),
    ("maid_backpack_big",30,&["minecraft:gray_wool","minecraft:gray_wool","minecraft:gray_wool","minecraft:gray_wool","minecraft:diamond","minecraft:gray_wool"]),
    ("maid_backpack_middle",20,&["minecraft:pink_wool","minecraft:pink_wool","minecraft:pink_wool","minecraft:pink_wool","minecraft:gold_ingot","minecraft:pink_wool"]),
    ("maid_backpack_small",10,&["minecraft:red_wool","minecraft:red_wool","minecraft:red_wool","minecraft:red_wool","minecraft:iron_ingot","minecraft:red_wool"]),
    ("mute_bauble",20,&["#wool","#wool","#wool","minecraft:clay_ball","minecraft:clay_ball","minecraft:clay_ball"]),
    ("nimble_fabric",20,&["minecraft:ender_pearl","minecraft:ender_pearl","minecraft:ender_pearl","#wool","#wool","#wool"]),
    ("projectile_protect_bauble",20,&["minecraft:nether_wart","minecraft:blue_dye","minecraft:shield","minecraft:shield","minecraft:shield","minecraft:shield"]),
    ("sanae_gohei",15,&["minecraft:stick","minecraft:stick","minecraft:stick","minecraft:stick","minecraft:paper","minecraft:paper"]),
    ("tank_backpack",20,&["touhou_little_maid:maid_backpack_middle","minecraft:bucket"]),
    ("trumpet",20,&["minecraft:gold_ingot","minecraft:gold_ingot","minecraft:iron_ingot","minecraft:iron_ingot","minecraft:iron_ingot","minecraft:note_block"]),
    ("ultramarine_orb_elixir",30,&["minecraft:emerald","minecraft:ender_pearl","minecraft:cyan_dye","minecraft:cyan_dye","minecraft:cyan_dye","minecraft:cyan_dye"]),
    ("wireless_io",20,&["minecraft:ender_pearl","#wooden_chest","minecraft:hopper"]),
    ("red_fox_scroll",10,&["minecraft:paper","minecraft:paper","minecraft:paper","minecraft:paper","minecraft:red_dye","minecraft:diamond"]),
    ("white_fox_scroll",10,&["minecraft:paper","minecraft:paper","minecraft:paper","minecraft:paper","minecraft:white_dye","minecraft:diamond"]),
    ("servant_bell",20,&["minecraft:gold_ingot","minecraft:gold_ingot","minecraft:gold_nugget","minecraft:gold_nugget","minecraft:stick","minecraft:stick"]),
];

fn matches(need:&str,actual:&str)->bool{
 match need {
 "#wooden_chest"=>matches!(actual,"minecraft:chest"|"minecraft:trapped_chest"),
 "#fishes"=>matches!(actual,"minecraft:cod"|"minecraft:salmon"|"minecraft:tropical_fish"|"minecraft:pufferfish"),
 "#planks"=>actual.starts_with("minecraft:")&&actual.ends_with("_planks"),
 "#glass_panes"=>actual=="minecraft:glass_pane"||(actual.starts_with("minecraft:")&&actual.ends_with("_stained_glass_pane")),
 "#wool_carpets"=>actual.starts_with("minecraft:")&&actual.ends_with("_carpet")&&actual!="minecraft:moss_carpet"&&actual!="minecraft:pale_moss_carpet",
 "#wool"=>actual.starts_with("minecraft:")&&actual.ends_with("_wool"),
 _=>need==actual,
 }
}
pub fn lookup(items:&[String])->Option<(&'static str,i32)>{
 RECIPES.iter().find(|(_,_,needs)|{
  if items.len()!=needs.len(){return false}
  let mut seen=0u8;
  for n in *needs{
   let Some(i)=(0..items.len()).find(|i|seen&(1<<i)==0&&matches(n,&items[*i]))else{return false};
   seen|=1<<i;
  }
  true
 }).map(|(name,cost,_)|(*name,*cost))
}
#[test]fn official_costs_and_multisets(){
 assert_eq!(RECIPES.len(),36);
 assert_eq!(lookup(&["minecraft:oak_planks","minecraft:red_dye","minecraft:spruce_planks","minecraft:obsidian","minecraft:diamond","minecraft:obsidian"].map(String::from)),Some(("maid_beacon",20)));
 assert_eq!(lookup(&["minecraft:pink_wool","minecraft:oak_planks","minecraft:pink_wool","minecraft:spruce_planks","minecraft:pink_wool","minecraft:birch_planks"].map(String::from)),Some(("maid_bed",20)));
 assert_eq!(lookup(&["minecraft:diamond","minecraft:paper","minecraft:paper","minecraft:red_dye","minecraft:paper","minecraft:paper"].map(String::from)),Some(("red_fox_scroll",10)));
 assert_eq!(lookup(&["minecraft:diamond","minecraft:paper","minecraft:paper","minecraft:white_dye","minecraft:paper","minecraft:paper"].map(String::from)),Some(("white_fox_scroll",10)));
 assert_eq!(lookup(&["minecraft:barrel","minecraft:oak_planks","minecraft:birch_planks","minecraft:cherry_planks","minecraft:glass_pane","minecraft:red_stained_glass_pane"].map(String::from)),Some(("snack_cabinet",10)));
 assert_eq!(lookup(&["minecraft:barrel","minecraft:oak_planks","minecraft:birch_planks","minecraft:cherry_planks","minecraft:glass","minecraft:glass_pane"].map(String::from)),None);
 assert_eq!(lookup(&["minecraft:furnace".into(),"touhou_little_maid:maid_backpack_middle".into()]),Some(("furnace_backpack",20)));
 assert_eq!(lookup(&["minecraft:chest","minecraft:bamboo","minecraft:bamboo","minecraft:bamboo","minecraft:bamboo","minecraft:red_carpet"].map(String::from)),Some(("picnic_basket",20)));
 assert_eq!(lookup(&["minecraft:diamond".into()]),None);
}
