//! Touch-friendly management overlay on a real server-owned NCLR container.
use mod_api::*;
use mod_api::text::TextContent;
use std::{sync::Mutex,collections::VecDeque};
use super::maid_inventory as inv;
const PREFIX:&str="nclr.touhou_little_maid.";
const TASKS:&[(&str,&str)]=&[
 ("attack","minecraft:iron_sword"),("ranged_attack","minecraft:bow"),("crossbow_attack","minecraft:crossbow"),("danmaku_attack","minecraft:blaze_rod"),("trident_attack","minecraft:trident"),("farm","minecraft:iron_hoe"),("melon","minecraft:melon_slice"),("cocoa","minecraft:cocoa_beans"),("shears","minecraft:shears"),("sugar_cane","minecraft:sugar_cane"),("honey","minecraft:honey_bottle"),("grass","minecraft:short_grass"),("snow","minecraft:snowball"),("feed","minecraft:bread"),("milk","minecraft:milk_bucket"),("torch","minecraft:torch"),("feed_animal","minecraft:wheat"),("extinguishing","minecraft:water_bucket"),("board_games","minecraft:book"),("fishing","minecraft:fishing_rod"),("guard_owner","minecraft:bell"),("cook","minecraft:bread"),("brew","minecraft:potion")];
const PAGE:usize=11;
const W:f32=338.;const H:f32=232.;
#[derive(Clone,Copy)]
struct Layout{origin:[f32;2],scale:f32}
impl Layout{
 fn new(size:[f32;2])->Self{let scale=((size[0]-8.)/W).min((size[1]-8.)/H).clamp(0.35,1.);Self{origin:[(size[0]-W*scale)/2.,(size[1]-H*scale)/2.],scale}}
 fn r(self,x:f32,y:f32,w:f32,h:f32)->[f32;4]{[self.origin[0]+x*self.scale,self.origin[1]+y*self.scale,w*self.scale,h*self.scale]}
 fn hit(self,m:[f32;2],r:[f32;4])->bool{let p=self.r(r[0],r[1],r[2],r[3]);m[0]>=p[0]&&m[0]<p[0]+p[2]&&m[1]>=p[1]&&m[1]<p[1]+p[3]}
}
#[derive(Clone,Copy)] enum Action{Click(usize,bool),Attack(usize),Work(usize),BoardCommand(bool),Close,Device,Home,Pickup,BagPage,Skin(bool),Shift(bool),SkinOpen,SkinPick(usize),SkinPage(bool)}
#[derive(Clone,Copy)] struct Request {menu:MenuRef,action:Action}
static BOARD_VIEW:Mutex<bool>=Mutex::new(false);
static PENDING:Mutex<VecDeque<Request>>=Mutex::new(VecDeque::new());
static DRAG:Mutex<Option<(MenuRef,usize)>>=Mutex::new(None);
static VIEW:Mutex<Option<(MenuRef,Layout,usize)>>=Mutex::new(None);
pub fn clear(){*BOARD_VIEW.lock().unwrap_or_else(|e|e.into_inner())=false;PENDING.lock().unwrap_or_else(|e|e.into_inner()).clear();*DRAG.lock().unwrap_or_else(|e|e.into_inner())=None;*VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;}
pub fn valid(host:&dyn ClientHost,screen:&ScreenView<'_>)->Option<(MenuRef,u32)>{
 if screen.id!="inventory"{return None}
 let TextContent::Translatable{key,arguments,..}=&screen.title?.content else{return None};
 if key!="nclr.touhou_little_maid.management"{return None}
 let TextContent::Literal(s)=&arguments.first()?.content else{return None};
 let id=s.parse().ok()?;
 let menu=host.local_player()?.container_menu(host)?;
 if menu.slot_count(host)!=Some(inv::CONTAINER+36){return None;}
 Some((menu,id))
}
fn tr(host:&dyn ClientHost,k:&str,fallback:&str)->String{host.translate(k).unwrap_or_else(||fallback.to_owned())}
fn loc(host:&dyn ClientHost,k:&str,fallback:&str)->String{tr(host,&format!("{PREFIX}{k}"),fallback)}
fn label(d:&mut dyn DrawContext,l:Layout,x:f32,y:f32,s:&str,c:u32){let r=l.r(x,y,0.,0.);d.text(s,[r[0],r[1]],c,false)}
fn rect(d:&mut dyn DrawContext,l:Layout,r:[f32;4],color:u32){d.fill(l.r(r[0],r[1],r[2],r[3]),color)}
// Use the game's actual vanilla chest GUI atlas for the panel borders and slot
// art, without reusing its chest layout. All controls use the native widget.
fn panel(d:&mut dyn DrawContext,l:Layout,r:[f32;4]){
 let [x,y,w,h]=r;let t="gui/container/generic_54";
 rect(d,l,r,0xffc6c6c6);
 let parts=[
 ([0.,0.,4.,4.],[x,y,4.,4.]),([172.,0.,4.,4.],[x+w-4.,y,4.,4.]),
 ([0.,218.,4.,4.],[x,y+h-4.,4.,4.]),([172.,218.,4.,4.],[x+w-4.,y+h-4.,4.,4.]),
 ([4.,0.,1.,4.],[x+4.,y,w-8.,4.]),([4.,218.,1.,4.],[x+4.,y+h-4.,w-8.,4.]),
 ([0.,8.,4.,1.],[x,y+4.,4.,h-8.]),([172.,8.,4.,1.],[x+w-4.,y+4.,4.,h-8.])];
 for (src,dst) in parts{let _=d.sprite(t,src,l.r(dst[0],dst[1],dst[2],dst[3]),None);}
}
fn button(d:&mut dyn DrawContext,l:Layout,r:[f32;4],hover:bool,active:bool,enabled:bool){
 let _=d.widget_button(l.r(r[0],r[1],r[2],r[3]),&Text::literal(""),enabled,hover||active);
}
fn slot(d:&mut dyn DrawContext,l:Layout,r:[f32;4],locked:bool,hover:bool){
 let tint=if locked{Some(0xff686868)}else{None};
 if !d.sprite("gui/container/generic_54",[7.,17.,18.,18.],l.r(r[0],r[1],r[2],r[3]),tint){
  rect(d,l,r,0xff373737);rect(d,l,[r[0]+1.,r[1]+1.,r[2]-2.,r[3]-2.],if locked{0xff4b4b4b}else{0xff8b8b8b});
 }
 if hover&&!locked{rect(d,l,[r[0]+1.,r[1]+1.,r[2]-2.,r[3]-2.],0x30ffffff);}
}
fn icon(host:&dyn ClientHost,d:&mut dyn DrawContext,l:Layout,name:&str,x:f32,y:f32,n:f32){
 if let Some(k)=Identifier::parse_namespaced(name).and_then(|k|host.item_key(&k)){let r=l.r(x,y,n,n);d.item(k,[r[0],r[1]],r[2]);}
}
fn stack(d:&mut dyn DrawContext,l:Layout,s:&ItemStack,r:[f32;4]){
 let a=l.r(r[0]+1.,r[1]+1.,r[2]-2.,r[3]-2.);d.item_stack(s,[a[0],a[1]],a[2]);
 if s.count()>1{let n=s.count().to_string();let x=a[0]+a[2]-d.text_width(&n);d.text(&n,[x,a[1]+a[3]-8.],0xffffffff,true);}
}
fn slot_rect(i:usize)->Option<[f32;4]>{
 match i{
 0..=5=>Some([168.+(i%2) as f32*18.,55.+(i/2) as f32*18.,17.,17.]),
 6..=41=>Some([209.+((i-6)%6) as f32*18.,45.+((i-6)/6) as f32*18.,17.,17.]),
 inv::BACKPACK=>Some([177.,116.,23.,23.]),
 48..=53=>Some([209.+(i-48) as f32*18.,23.,17.,17.]),
 54..=89=>Some([168.+((i-54)%9) as f32*18.,159.+((i-54)/9) as f32*18.,17.,17.]),
 _=>None
 }
}
fn task_rect(row:usize)->[f32;4]{[4.,22.+row as f32*18.,78.,17.]}
fn task_total()->usize{TASKS.len()+3}
fn pages()->usize{task_total().div_ceil(PAGE)}
fn task_info(i:usize)->(&'static str,&'static str,Option<usize>){
 match i{0=>("follow","minecraft:feather",Some(inv::FOLLOW)),1=>("stand","minecraft:armor_stand",Some(inv::STAND_SLOT)),2=>("sit","minecraft:red_bed",Some(inv::SIT)),_=>{let (n,icon)=TASKS[i-3];(n,icon,if (3..=7).contains(&i) || super::maid_work::supported(i){Some(inv::FOLLOW)}else{None})}}
}
fn task_name(host:&dyn ClientHost,i:usize)->String{
 let (n,_,_)=task_info(i);
 if i<3{loc(host,n,n)}else{tr(host,&format!("task.touhou_little_maid.{n}"),n)}
}
fn mode(host:&dyn ClientHost,menu:MenuRef)->usize{
 let key=menu.slot(host,inv::STATUS).flatten().map(|s|s.item());
 if key==Identifier::parse_namespaced("minecraft:armor_stand").and_then(|x|host.item_key(&x)){1}
 else if key==Identifier::parse_namespaced("minecraft:red_bed").and_then(|x|host.item_key(&x)){2}
 else if key==Identifier::parse_namespaced("minecraft:iron_sword").and_then(|x|host.item_key(&x)){3}else{0}
}
fn draw_bar(d:&mut dyn DrawContext,l:Layout,y:f32,color:u32,pct:f32){
 rect(d,l,[91.,y,67.,7.],0xff4a4042);
 rect(d,l,[92.,y+1.,65.*pct.clamp(0.,1.),5.],color);
}
pub fn render(host:&dyn ClientHost,event:&mut ScreenRenderPostEvent<'_>){
 let Some((menu,id))=valid(host,event.screen)else{return;};
 let d=&mut *event.draw;let l=Layout::new(d.size());let mouse=event.screen.mouse;
 let page={let mut v=VIEW.lock().unwrap_or_else(|e|e.into_inner());let p=v.as_ref().filter(|(m,_,_)|*m==menu).map_or(0,|(_,_,p)|*p);*v=Some((menu,l,p));p};
 let current=mode(host,menu);
 let status=menu.slot(host,inv::STATUS).flatten();
 let read=|key:&str|status.as_ref().and_then(|s|inv::status_data(host,s,key));
 let current=read("work").filter(|n|*n>0).map_or(current,|n|n as usize);
 let favor=read("favor").unwrap_or(0).clamp(0,384);
 let accessory_page=read("page").unwrap_or(0).clamp(0,4) as usize;
 let selected=read("selected").unwrap_or(-1);
 let view=view_of(host,menu);
 if view!=0 {
  match view {
   1=>draw_craft(host,d,l,menu,mouse),
   2=>draw_oven(host,d,l,menu,mouse),
   3=>draw_tank(host,d,l,menu,mouse),
   4=>draw_skin_picker(host,d,l,id,selected.max(0) as usize,read("skin").unwrap_or(0),mouse),
   _=>{panel(d,l,[1.,1.,336.,230.]);label(d,l,8.,7.,"设备界面",0xff404040);label(d,l,8.,40.,"该背包的界面还在制作中。",0xff606060);
       button(d,l,[8.,200.,62.,20.],l.hit(mouse,[8.,200.,62.,20.]),false,true);label(d,l,24.,206.,"返回",0xffffffff);
       for i in 54..90{let Some(r)=slot_rect(i)else{continue};slot(d,l,r,false,l.hit(mouse,r));if let Some(s)=menu.slot(host,i).flatten(){stack(d,l,&s,r);}}}
  }
  return;
 }
 let board_view=current==21;
 *BOARD_VIEW.lock().unwrap_or_else(|e|e.into_inner())=board_view;
 if board_view {
  let cells=status.as_ref().and_then(|s|ItemResource::of(s).value(host,&ComponentId::new("minecraft:custom_data")?)).and_then(|t|match t {Tag::Compound(d)=>match d.get(&"board".into()){Some(Tag::String(v))=>Some(v.to_string_lossy()),_=>None},_=>None}).unwrap_or_else(||".".repeat(81));
  panel(d,l,[1.,1.,336.,230.]);
  label(d,l,12.,8.,"酒狐 · 五子棋",0xff404040);
  label(d,l,220.,8.,super::maid_board::result(&cells),0xff404040);
  for i in 0..81 {
   let r=[74.+(i%9) as f32*21.,27.+(i/9) as f32*21.,20.,20.];
   slot(d,l,r,false,l.hit(mouse,r));
   match cells.as_bytes().get(i) {
    Some(b'X')=>label(d,l,r[0]+6.,r[1]+5.,"●",0xff303030),
    Some(b'O')=>label(d,l,r[0]+6.,r[1]+5.,"●",0xffeeeeee),
    _=>{}
   }
  }
  button(d,l,[8.,192.,60.,20.],l.hit(mouse,[8.,192.,60.,20.]),false,true);
  label(d,l,17.,198.,"重新开始",0xffffffff);
  button(d,l,[270.,192.,60.,20.],l.hit(mouse,[270.,192.,60.,20.]),false,true);
  label(d,l,287.,198.,"返回",0xffffffff);
  return;
 }
 // Screen uses vanilla atlas and buttons while retaining the three-pane layout.
 rect(d,l,[0.,0.,W,H],0x00000000);
 panel(d,l,[1.,1.,84.,230.]);panel(d,l,[86.,1.,78.,230.]);panel(d,l,[165.,1.,172.,230.]);
 let dark=0xff404040;let muted=0xff606060;
 label(d,l,6.,6.,&loc(host,"work_modes","Tasks"),dark);
 button(d,l,[47.,4.,14.,14.],l.hit(mouse,[47.,4.,14.,14.]),false,page>0);
 button(d,l,[62.,4.,14.,14.],l.hit(mouse,[62.,4.,14.,14.]),false,page+1<pages());
 label(d,l,51.,7.,"<",0xffffffff);label(d,l,66.,7.,">",0xffffffff);
 let mut tip:Option<Vec<Text>>=None;
 for row in 0..PAGE{
  let i=page*PAGE+row;if i>=task_total(){break}
  let (n,asset,action)=task_info(i);let r=task_rect(row);let hover=l.hit(mouse,r);
  // 好感度等级不够的工作模式显示为锁定状态。
  let need=if i>=3{super::maid_work::required_level(i)}else{0};
  let locked=i>=3 && inv::favor_level(favor)<need;
  let enabled=action.is_some() && !locked;
  button(d,l,r,hover,i==current,enabled);icon(host,d,l,asset,r[0]+1.,r[1]+1.,15.);
  let name=task_name(host,i);
  label(d,l,r[0]+19.,r[1]+4.,&name,if enabled{0xffffffff}else{0xffa0a0a0});
  if hover{
    let desc=if i<3{format!("{PREFIX}{n}_desc")}else{format!("task.touhou_little_maid.{n}.desc")};
    let mut t=vec![Text::literal(name),Text::translate(desc,vec![])];
    if locked{t.push(Text::translate("gui.touhou_little_maid.bauble_button.need_favorability_level",vec![Text::literal(need.to_string())]));}
    else if action.is_none(){t.push(Text::translate(format!("{PREFIX}pending"),vec![]));}
    tip=Some(t);
  }
 }
 label(d,l,5.,223.,&format!("{}/{}",page+1,pages()),muted);
 button(d,l,[90.,4.,70.,14.],l.hit(mouse,[90.,4.,70.,14.]),false,true);label(d,l,93.,7.,&format!("{} > ",super::skins::name(read("skin").unwrap_or(0))),0xffffffff);
 rect(d,l,[90.,20.,70.,90.],0xff151515);
 // Actual entity renderer is used even inside the UI in NCLR.
 let view=l.r(91.,21.,68.,88.);let box_rect=[view[0],view[1],view[0]+view[2],view[1]+view[3]];
 let geo=host.entity(id).map(GuiEntity::existing).unwrap_or_else(||GuiEntity::kind(super::MAID));
 let _=d.entity(&geo,GuiEntityView::new(box_rect,43.*l.scale,0.0,GuiEntityLook::Turned{yaw:0.,pitch:0.}));
 let max:f32=match inv::favor_level(favor){0=>20.,1=>30.,2=>40.,_=>80.};
 let (hp,arm)=host.entity(id).and_then(|e|host.living(e)).map(|e|(e.health(host).unwrap_or(0.),e.attribute_value(host,"minecraft:armor").unwrap_or(0.) as f32)).unwrap_or((0.,0.));
 label(d,l,91.,113.,&format!("{} {:.0}/{:.0}",loc(host,"health","HP"),hp,max),dark);draw_bar(d,l,124.,0xffcc514d,hp/max.max(1.));
 label(d,l,91.,134.,&format!("{} {:.0}",loc(host,"armor","Armor"),arm),dark);draw_bar(d,l,145.,0xff489bb8,arm/20.);
 button(d,l,[90.,150.,70.,15.],l.hit(mouse,[90.,150.,70.,15.]),false,true);label(d,l,93.,153.,&format!("日程：{} >",super::maid_schedule::name(read("shift").unwrap_or(2))),0xffffffff);
 let device=device_kind(host,menu);
 if device>0 {
  button(d,l,[90.,167.,70.,17.],l.hit(mouse,[90.,167.,70.,17.]),false,true);
  let name=match device{1=>"工作台背包",2=>"熔炉背包",_=>"水箱背包"};
  label(d,l,94.,171.,name,0xffffffff);
 } else {
  button(d,l,[90.,167.,70.,17.],false,true,true);label(d,l,94.,171.,&task_name(host,current),0xffffffff);
 }
 label(d,l,91.,188.,&format!("{} {}/3",loc(host,"favor_label","好感等级"),inv::favor_level(favor)),muted);
 let tier=inv::favor_level(favor);
 let next=if tier>=3 {String::new()} else {
  let target=match tier{0=>64,1=>192,_=>384};
  format!("差{}",(target-favor).max(0))
 };
 let detail=if next.is_empty(){format!("{}/384",favor)}else{format!("{}/384  {next}",favor)};
 label(d,l,91.,199.,&detail,muted);

 button(d,l,[90.,211.,22.,15.],l.hit(mouse,[90.,211.,22.,15.]),false,true);label(d,l,92.,214.,"语音",0xffffffff);
 button(d,l,[113.,211.,23.,15.],l.hit(mouse,[113.,211.,23.,15.]),read("home")==Some(1),true);label(d,l,115.,214.,"家园",0xffffffff);
 button(d,l,[137.,211.,23.,15.],l.hit(mouse,[137.,211.,23.,15.]),read("pickup")!=Some(0),true);label(d,l,139.,214.,"拾取",0xffffffff);
 label(d,l,169.,6.,&loc(host,"equipment_bag","Equipment / storage"),dark);
 button(d,l,[317.,4.,16.,14.],l.hit(mouse,[317.,4.,16.,14.]),false,true);label(d,l,322.,7.,"×",0xffffffff);
 label(d,l,168.,24.,&loc(host,"accessory","Accessory"),muted);
 label(d,l,168.,34.,&format!("{}/5 >",accessory_page+1),muted);
 if l.hit(mouse,[166.,21.,40.,19.]){tip=Some(vec![Text::literal("左键下一页，右键上一页")]);}
 label(d,l,168.,44.,&loc(host,"equipment","Equipment"),muted);
 let pack=menu.slot(host,inv::BACKPACK).flatten();let cap=pack.as_ref().map_or(9,|s|inv::capacity(host,s));
 let offset=inv::bag_offset(cap,read("bag_page").unwrap_or(0) as usize);
 let pack_label=format!("{}/45",cap);
 label(d,l,169.,139.,&pack_label,muted);
 if cap>36 {button(d,l,[245.,4.,69.,14.],l.hit(mouse,[245.,4.,69.,14.]),offset>0,true);label(d,l,249.,7.,if offset==0{"背包 1/2 >"}else{"背包 2/2 <"},0xffffffff);}
 
 label(d,l,168.,149.,&loc(host,"player_inventory_short","Items"),dark);
 let names=["head","chest","legs","feet","mainhand","offhand"];
 for i in (0..=42).chain(48..90){
  let Some(r)=slot_rect(i)else{continue};let locked=((6..=41).contains(&i)&&i-6+offset>=cap)||((48..=53).contains(&i)&&accessory_page*6+i-48>=inv::bauble_limit(favor));
  let hover=l.hit(mouse,r);
  slot(d,l,r,locked,hover);
  if selected==i as i32{rect(d,l,[r[0]+1.,r[1]+1.,r[2]-2.,r[3]-2.],0x7090c8ff);}
  if locked{label(d,l,r[0]+5.,r[1]+4.,"×",0xffb0b0b0);if hover{tip=Some(vec![Text::translate(format!("{PREFIX}{}",if i<42{"locked_bag"}else{"pending"}),vec![])]);}}
  else if let Some(s)=menu.slot(host,i).flatten(){stack(d,l,&s,r);if hover{tip=Some(vec![Text::literal(host.hover_name(&s))]);}}
  else if i<6{
   // Vanilla player inventory's empty armor and offhand sprites.
   let sprites=["container/slot/helmet","container/slot/chestplate","container/slot/leggings","container/slot/boots","","container/slot/shield"];
   if i==4 {
    icon(host,d,l,"minecraft:iron_sword",r[0]+1.,r[1]+1.,15.);
    rect(d,l,[r[0]+1.,r[1]+1.,15.,15.],0x558b8b8b);
   } else {
    let _=d.sprite(sprites[i],[0.,0.,16.,16.],l.r(r[0]+1.,r[1]+1.,15.,15.),None);
   }
   if hover{tip=Some(vec![Text::translate(format!("{PREFIX}slot_{}",names[i]),vec![]),Text::literal("先点击物品，再点击装备槽")]);}
  }
  else if (48..=53).contains(&i){if hover{tip=Some(vec![Text::translate(format!("{PREFIX}accessory"),vec![])]);}}
  else if i==inv::BACKPACK{icon(host,d,l,"touhou_little_maid:maid_backpack_small",r[0]+4.,r[1]+4.,15.);if hover{tip=Some(vec![Text::translate(format!("{PREFIX}bag_equip_tip"),vec![])]);}}
 }
 if let Some(t)=tip{let _=d.gui_tooltip(&t,mouse);}
}

fn view_of(host:&dyn ClientHost,menu:MenuRef)->usize{
 let status=menu.slot(host,inv::STATUS).flatten();
 status.as_ref().and_then(|s|inv::status_data(host,s,"view")).unwrap_or(0).clamp(0,4) as usize
}
fn device_kind(host:&dyn ClientHost,menu:MenuRef)->usize{
 let Some(pack)=menu.slot(host,inv::BACKPACK).flatten()else{return 0};
 match pack.item().id(host).rsplit(':').next().unwrap_or("") {
  "crafting_table_backpack"=>1,"furnace_backpack"=>2,"tank_backpack"=>3,_=>0
 }
}
fn skin_rect(i:usize)->[f32;4]{[8.+(i%3) as f32*71.,27.+(i/3) as f32*50.,68.,46.]}
const SKIN_PREV:[f32;4]=[90.,200.,34.,20.];const SKIN_NEXT:[f32;4]=[180.,200.,34.,20.];
fn draw_skin_picker(host:&dyn ClientHost,d:&mut dyn DrawContext,l:Layout,entity:u32,page:usize,current:i32,mouse:[f32;2]){
 let page=page.min(super::skins::pages()-1);panel(d,l,[1.,1.,336.,230.]);label(d,l,8.,7.,"原版女仆模型",0xff404040);
 label(d,l,237.,7.,&format!("{}/{}",current+1,super::skins::MAX_MODEL+1),0xff606060);
 for i in 0..super::skins::PAGE_SIZE{let Some(n)=super::skins::page_model(page,i)else{continue};let r=skin_rect(i);button(d,l,r,l.hit(mouse,r),n==current,true);label(d,l,r[0]+5.,r[1]+15.,super::skins::name(n),0xffffffff);if n==current{label(d,l,r[0]+5.,r[1]+28.,"已选择",0xffd6f4ca);}}
 rect(d,l,[227.,24.,101.,159.],0xff151515);let v=l.r(229.,26.,97.,155.);let geo=host.entity(entity).map(GuiEntity::existing).unwrap_or_else(||GuiEntity::kind(super::MAID));let _=d.entity(&geo,GuiEntityView::new([v[0],v[1],v[0]+v[2],v[1]+v[3]],65.*l.scale,0.,GuiEntityLook::Turned{yaw:0.,pitch:0.}));label(d,l,230.,185.,super::skins::name(current),0xff404040);
 button(d,l,BACK_BTN,l.hit(mouse,BACK_BTN),false,true);label(d,l,25.,206.,"返回",0xffffffff);
 button(d,l,SKIN_PREV,l.hit(mouse,SKIN_PREV),false,page>0);label(d,l,104.,206.,"<",0xffffffff);
 label(d,l,139.,206.,&format!("{}/{}",page+1,super::skins::pages()),0xff404040);
 button(d,l,SKIN_NEXT,l.hit(mouse,SKIN_NEXT),false,page+1<super::skins::pages());label(d,l,193.,206.,">",0xffffffff);
}
fn craft_rect(i:usize)->[f32;4]{[180.+(i%3) as f32*24.,52.+(i/3) as f32*24.,22.,22.]}
const RESULT:[f32;4]=[274.,78.,24.,24.];
const BACK_BTN:[f32;4]=[8.,200.,62.,20.];
const CLEAR_BTN:[f32;4]=[78.,200.,62.,20.];
fn draw_craft(host:&dyn ClientHost,d:&mut dyn DrawContext,l:Layout,menu:MenuRef,mouse:[f32;2]){
 panel(d,l,[1.,1.,336.,230.]);
 label(d,l,8.,7.,"工作台背包 · 3×3 合成",0xff404040);
 label(d,l,8.,24.,"先点材料、再点格子；点成品取走一份。",0xff606060);
 for i in 0..9{
  let r=craft_rect(i);
  slot(d,l,r,false,l.hit(mouse,r));
  if let Some(s)=menu.slot(host,i).flatten(){stack(d,l,&s,r);}
 }
 slot(d,l,RESULT,false,l.hit(mouse,RESULT));
 if let Some(s)=menu.slot(host,9).flatten(){stack(d,l,&s,RESULT);}
 label(d,l,256.,86.,"→",0xff404040);
 button(d,l,BACK_BTN,l.hit(mouse,BACK_BTN),false,true);
 label(d,l,26.,206.,"返回",0xffffffff);
 button(d,l,CLEAR_BTN,l.hit(mouse,CLEAR_BTN),false,true);
 label(d,l,96.,206.,"清空",0xffffffff);
 label(d,l,150.,206.,"下方是玩家物品",0xff606060);
 for i in 54..90{
  let Some(r)=slot_rect(i)else{continue};
  slot(d,l,r,false,l.hit(mouse,r));
  if let Some(s)=menu.slot(host,i).flatten(){stack(d,l,&s,r);}
 }
}

const OVEN_IN:[f32;4]=[176.,50.,22.,22.];
const OVEN_FUEL:[f32;4]=[176.,104.,22.,22.];
const OVEN_OUT:[f32;4]=[246.,72.,24.,24.];
fn status_int(host:&dyn ClientHost,menu:MenuRef,key:&str)->i32{
 let status=menu.slot(host,inv::STATUS).flatten();
 status.as_ref().and_then(|s|inv::status_data(host,s,key)).unwrap_or(0)
}
fn draw_oven(host:&dyn ClientHost,d:&mut dyn DrawContext,l:Layout,menu:MenuRef,mouse:[f32;2]){
 panel(d,l,[1.,1.,336.,230.]);
 label(d,l,8.,7.,"熔炉背包",0xff404040);
 let prog=status_int(host,menu,"prog");let flame=status_int(host,menu,"flame");
 // 火焰：从底部往上点亮。
 rect(d,l,[206.,58.,12.,36.],0xff8b8b8b);
 if flame>0 {let h=36.*flame as f32/1000.;rect(d,l,[206.,58.+36.-h,12.,h],0xffff9b30);}
 label(d,l,198.,96.,"燃料",0xff404040);
 // 进度箭头：左右填充。
 rect(d,l,[204.,84.,36.,8.],0xff8b8b8b);
 if prog>0 {rect(d,l,[204.,84.,36.*prog as f32/1000.,8.],0xffffffff);}
 label(d,l,168.,30.,"输入",0xff404040);
 label(d,l,168.,96.,"燃料",0xff404040);
 label(d,l,240.,100.,"产出",0xff404040);
 for (r,i) in [(OVEN_IN,0usize),(OVEN_FUEL,1),(OVEN_OUT,2)]{
  slot(d,l,r,false,l.hit(mouse,r));
  if let Some(s)=menu.slot(host,i).flatten(){stack(d,l,&s,r);}
 }
 let running=if prog>0{"正在烧炼"}else{"待机"};
 label(d,l,150.,134.,&format!("{} · 进度 {}%",running,prog/10),0xff404040);
 button(d,l,BACK_BTN,l.hit(mouse,BACK_BTN),false,true);
 label(d,l,26.,206.,"返回",0xffffffff);
 label(d,l,150.,206.,"下方是玩家物品",0xff606060);
 for i in 54..90{
  let Some(r)=slot_rect(i)else{continue};
  slot(d,l,r,false,l.hit(mouse,r));
  if let Some(s)=menu.slot(host,i).flatten(){stack(d,l,&s,r);}
 }
}
fn draw_tank(host:&dyn ClientHost,d:&mut dyn DrawContext,l:Layout,menu:MenuRef,mouse:[f32;2]){
 panel(d,l,[1.,1.,336.,230.]);
 label(d,l,8.,7.,"水箱背包",0xff404040);
 let water=status_int(host,menu,"water").max(0);
 let cap=status_int(host,menu,"cap").max(1);
 let tank=[150.,44.,70.,110.];
 rect(d,l,tank,0xff8b8b8b);
 let h=tank[3]*water as f32/cap as f32;
 if h>0. {rect(d,l,[tank[0],tank[1]+tank[3]-h,tank[2],h],0xff3f76e4);}
 label(d,l,154.,160.,&format!("{} / {} mB",water,cap),0xff404040);
 label(d,l,230.,48.,"泡在水里每 0.5 秒",0xff404040);
 label(d,l,230.,62.,"自动补水 250 mB。",0xff404040);
 label(d,l,230.,84.,"灭火模式手持空手",0xff404040);
 label(d,l,230.,98.,"也能熄火，",0xff404040);
 label(d,l,230.,112.,"每次消耗 100 mB。",0xff404040);
 button(d,l,BACK_BTN,l.hit(mouse,BACK_BTN),false,true);
 label(d,l,26.,206.,"返回",0xffffffff);
 label(d,l,150.,206.,"下方是玩家物品",0xff606060);
 for i in 54..90{
  let Some(r)=slot_rect(i)else{continue};
  slot(d,l,r,false,l.hit(mouse,r));
  if let Some(s)=menu.slot(host,i).flatten(){stack(d,l,&s,r);}
 }
}

fn queue(menu:MenuRef,action:Action){
 let mut q=PENDING.lock().unwrap_or_else(|e|e.into_inner());
 // Keep the selection and destination requests in order, even when the
 // player taps twice before the following game tick.
 if q.len()<16{q.push_back(Request{menu,action});}
}
fn slot_at(l:Layout,mouse:[f32;2])->Option<usize>{
 (0..=42).chain(48..90).find(|&i|slot_rect(i).is_some_and(|r|l.hit(mouse,r)))
}
pub fn release(host:&dyn ClientHost,event:&mut ScreenMouseButtonReleasedPreEvent<'_>)->Flow{
 let from=DRAG.lock().unwrap_or_else(|e|e.into_inner()).take();
 let Some((menu,_))=valid(host,event.screen)else{return Flow::Continue};
 if event.button==0 && view_of(host,menu)==0{
   if let Some((m,source))=from.filter(|(m,_)|*m==menu){
     let v=VIEW.lock().unwrap_or_else(|e|e.into_inner());if let Some((_,l,_))=*v{
       if let Some(dest)=slot_at(l,event.screen.mouse).filter(|i|*i!=source){queue(m,Action::Click(dest,false));}
     }
   }
 }
 Flow::Cancel
}
pub fn press(host:&dyn ClientHost,event:&mut ScreenMouseButtonPressedPreEvent<'_>)->Flow{
 let Some((menu,_))=valid(host,event.screen)else{return Flow::Continue};
 let mut v=VIEW.lock().unwrap_or_else(|e|e.into_inner());
 let Some((m,l,page))=v.as_mut()else{return Flow::Cancel};if *m!=menu{return Flow::Cancel}
 let mouse=event.screen.mouse;let view=view_of(host,menu);let device=device_kind(host,menu);
 if event.button==0&&view==0&&menu.slot(host,inv::STATUS).flatten().and_then(|v|inv::status_data(host,&v,"selected")).unwrap_or(-1)<0&&!*BOARD_VIEW.lock().unwrap_or_else(|e|e.into_inner()){
  *DRAG.lock().unwrap_or_else(|e|e.into_inner())=slot_at(*l,mouse).filter(|i|menu.slot(host,*i).flatten().is_some()).map(|i|(menu,i));
 }
 let bag_has_page=menu.slot(host,inv::BACKPACK).flatten().is_some_and(|s|inv::capacity(host,&s)>36);
 press_at(menu,*l,page,mouse,event.button,view,device,bag_has_page)
}
fn press_at(menu:MenuRef,l:Layout,page:&mut usize,mouse:[f32;2],button:i32,view:usize,device:usize,bag_has_page:bool)->Flow{
 if view==4{
  if button==0{
   if l.hit(mouse,BACK_BTN){queue(menu,Action::Click(inv::BACKPACK,false));}
   else if l.hit(mouse,SKIN_PREV){queue(menu,Action::SkinPage(true));}
   else if l.hit(mouse,SKIN_NEXT){queue(menu,Action::SkinPage(false));}
   else{for i in 0..super::skins::PAGE_SIZE{if l.hit(mouse,skin_rect(i)){queue(menu,Action::SkinPick(i));break}}}
  }return Flow::Cancel
 }
 if view!=0 {
  if button==0 {
   match view {
    1=>{
     for i in 0..9 {if l.hit(mouse,craft_rect(i)){queue(menu,Action::Click(i,false));return Flow::Cancel}}
     if l.hit(mouse,RESULT){queue(menu,Action::Click(9,false));return Flow::Cancel}
     if l.hit(mouse,CLEAR_BTN){queue(menu,Action::Click(inv::FOLLOW,false));return Flow::Cancel}
    }
    2=>{
     for (r,i) in [(OVEN_IN,0usize),(OVEN_FUEL,1),(OVEN_OUT,2)] {
      if l.hit(mouse,r){queue(menu,Action::Click(i,false));return Flow::Cancel}
     }
    }
    _=>{}
   }
   if l.hit(mouse,BACK_BTN){queue(menu,Action::Click(inv::BACKPACK,false));return Flow::Cancel}
  }
  for i in 54..90 {if slot_rect(i).is_some_and(|r|l.hit(mouse,r)){queue(menu,Action::Click(i,button==1));return Flow::Cancel}}
  return Flow::Cancel
 }
 if *BOARD_VIEW.lock().unwrap_or_else(|e|e.into_inner()) {
  if button==0 {
   if l.hit(mouse,[8.,192.,60.,20.]){queue(menu,Action::BoardCommand(true));}
   else if l.hit(mouse,[270.,192.,60.,20.]){queue(menu,Action::BoardCommand(false));}
   else {for i in 0..81 {if l.hit(mouse,[74.+(i%9) as f32*21.,27.+(i/9) as f32*21.,20.,20.]){queue(menu,Action::Click(i,false));break;}}}
  }
  return Flow::Cancel
 }
 if (button==0||button==1)&&l.hit(mouse,[90.,150.,70.,15.]){queue(menu,Action::Shift(button==1));return Flow::Cancel}
 if (button==0||button==1)&&l.hit(mouse,[90.,4.,70.,14.]){queue(menu,if button==0{Action::SkinOpen}else{Action::Skin(true)});return Flow::Cancel}
 if button==0{
  if l.hit(mouse,[317.,4.,16.,14.]){queue(menu,Action::Close);return Flow::Cancel}
  if l.hit(mouse,[47.,4.,14.,14.]){*page=page.saturating_sub(1);return Flow::Cancel}
  if l.hit(mouse,[62.,4.,14.,14.]){*page=(*page+1).min(pages()-1);return Flow::Cancel}
  if device>0 && l.hit(mouse,[90.,167.,70.,17.]){queue(menu,Action::Device);return Flow::Cancel}
  if l.hit(mouse,[90.,211.,22.,15.]){queue(menu,Action::Click(inv::VOICE,false));return Flow::Cancel}
  if l.hit(mouse,[113.,211.,23.,15.]){queue(menu,Action::Home);return Flow::Cancel}
  if l.hit(mouse,[137.,211.,23.,15.]){queue(menu,Action::Pickup);return Flow::Cancel}
  if l.hit(mouse,[245.,4.,69.,14.])&&bag_has_page{queue(menu,Action::BagPage);return Flow::Cancel}
  for row in 0..PAGE{let i=*page*PAGE+row;if i<task_total()&&l.hit(mouse,task_rect(row)){
   if (3..=7).contains(&i){queue(menu,Action::Attack(i));}else if super::maid_work::supported(i){queue(menu,Action::Work(i));}else if let Some(action)=task_info(i).2{queue(menu,Action::Click(action,false));}return Flow::Cancel
  }}
 }
 if button==0||button==1{
  if l.hit(mouse,[166.,21.,40.,19.]){queue(menu,Action::Click(inv::STATUS,button==1));return Flow::Cancel}
  for i in (0..=42).chain(48..90){
   if slot_rect(i).is_some_and(|r|l.hit(mouse,r)){queue(menu,Action::Click(i,button==1));break;}
  }
 }
 Flow::Cancel
}
pub fn scroll(host:&dyn ClientHost,event:&mut ScreenMouseScrolledPreEvent<'_>)->Flow{
 if valid(host,event.screen).is_none(){return Flow::Continue;}
 if let Some((_,l,page))=VIEW.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){if l.hit(event.screen.mouse,[0.,0.,85.,H]){if event.scroll[1]<0.{*page=(*page+1).min(pages()-1)}else if event.scroll[1]>0.{*page=page.saturating_sub(1)}}}
 Flow::Cancel
}
pub fn tick(host:&mut dyn ClientHost){
 let Some(req)=PENDING.lock().unwrap_or_else(|e|e.into_inner()).pop_front()else{return};
 if host.local_player().and_then(|p|p.container_menu(host))!=Some(req.menu){return;}
 match req.action{Action::BoardCommand(reset)=>{req.menu.click(host,&[MenuClick::Swap{slot:inv::VOICE,with:SwapWith::Hotbar(if reset{7}else{8})}]);},Action::Work(i)=>{let n=super::maid_work::MODES.iter().position(|m|*m==i).unwrap_or(0);req.menu.click(host,&[MenuClick::Swap{slot:if n<9{inv::STATUS}else{inv::VOICE},with:SwapWith::Hotbar((n%9) as u8)}]);},Action::Attack(i)=>{req.menu.click(host,&[MenuClick::Swap{slot:inv::FOLLOW,with:SwapWith::Hotbar(i as u8)}]);},Action::Shift(back)=>{req.menu.click(host,&[MenuClick::Swap{slot:inv::STAND_SLOT,with:SwapWith::Hotbar(if back{6}else{5})}]);},Action::SkinOpen=>{req.menu.click(host,&[MenuClick::Swap{slot:inv::STAND_SLOT,with:SwapWith::Hotbar(7)}]);},Action::SkinPick(i)=>{req.menu.click(host,&[MenuClick::Swap{slot:inv::STAND_SLOT,with:SwapWith::Hotbar(i as u8)}]);},Action::SkinPage(back)=>{req.menu.click(host,&[MenuClick::Swap{slot:inv::STATUS,with:SwapWith::Hotbar(if back{0}else{1})}]);},Action::Skin(back)=>{req.menu.click(host,&[MenuClick::Swap{slot:inv::STAND_SLOT,with:SwapWith::Hotbar(if back{4}else{3})}]);},Action::BagPage=>{req.menu.click(host,&[MenuClick::Swap{slot:inv::STAND_SLOT,with:SwapWith::Hotbar(2)}]);},Action::Home=>{req.menu.click(host,&[MenuClick::Swap{slot:inv::STAND_SLOT,with:SwapWith::Hotbar(0)}]);},Action::Pickup=>{req.menu.click(host,&[MenuClick::Swap{slot:inv::STAND_SLOT,with:SwapWith::Hotbar(1)}]);},Action::Close=>{req.menu.close(host);},Action::Device=>{req.menu.click(host,&[MenuClick::Swap{slot:inv::BACKPACK,with:SwapWith::Hotbar(0)}]);},Action::Click(i,right)=>{req.menu.click(host,&[MenuClick::Pickup{slot:Some(i),button:if right{MouseButton::Right}else{MouseButton::Left}}]);}}
}

