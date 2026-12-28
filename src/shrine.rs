//! Original shrine revival behavior. Persistent owner escrow keeps the film
//! safe even if the shrine is mined or another player interacts.
use mod_api::*;
const SHRINE:&str="touhou_little_maid:shrine";
static FILM:AttachmentType<Compound>=AttachmentType{namespace:"touhou_little_maid",name:"shrine_film",default:Compound::new,codec:Some(AttachmentCodec{encode:|d|Ok(d.clone()),decode:|d|Ok(d.clone())}),copy_on_death:true,sync:false};
fn say(h:&mut dyn ServerHost,p:PlayerRef,t:&str){let _=p.action_bar(h,Text::literal(t));}
pub fn click(h:&mut dyn ServerHost,e:&mut RightClickBlockEvent<'_>)->Option<Flow>{
 if e.click.hand!=Hand::Main{return None}let p=h.player(e.click.player)?;if p.is_fake(h)!=Some(false)||p.is_spectator(h)!=Some(false){return None}
 let level=p.level(h)?;let pos=e.click.pos;if level.block(h,pos)?.id(h)!=SHRINE{return None}
 *e.cancellation_result=InteractionResult::SuccessServer;
 let holder=Holder::Player(p.uuid());let d=FILM.get_existing(h,holder).ok()?.unwrap_or_default();
 let old=match d.get(&"film".into()){Some(Tag::Compound(n))=>ItemStack::from_nbt(h,n),_=>None};
 let dim=level.dimension().id(h)?;
 if p.entity().is_shift_key_down(h)==Some(true){
  if let Some(s)=old{let ok=h.transaction(|h,tx|{super::give::give(h,tx,p.uuid(),&s)?;FILM.set(h,holder,Compound::new()).map_err(|_|())}).is_ok();say(h,p,if ok{"已取回胶片。"}else{"背包满，胶片仍保存。"});}
  return Some(Flow::Cancel)
 }
 if let Some(old)=old{
  if e.click.stack.is_some(){say(h,p,"神龛已有胶片，空手右键复活，潜行取回。");return Some(Flow::Cancel)}
  let Some(info)=super::maid_film::data(h,&old)else{return Some(Flow::Cancel)};
  if super::maid_items::str_tag(&info,"owner").as_deref()!=Some(&format!("{:032x}",p.uuid())){say(h,p,"胶片不属于你。");return Some(Flow::Cancel)}
  if super::maid_items::str_tag(&d,"dimension").as_deref()!=Some(&dim)||["x","y","z"].iter().enumerate().any(|(i,k)|super::maid_items::int_tag(&d,k)!=Some(pos[i])){say(h,p,"胶片在另一座神龛，潜行右键取回。");return Some(Flow::Cancel)}
  let l=h.living(p.entity())?;let hp=l.health(h)?;let max=l.max_health(h)?;let creative=p.game_mode(h)==Some(GameMode::Creative);
  if !creative&&(max<=2.||hp<max*0.5+1.){say(h,p,"生命值过低，无法复活女仆。");return Some(Flow::Cancel)}
  if !(1..=2).all(|dy|level.block(h,[pos[0],pos[1]+dy,pos[2]]).is_some_and(|b|b.id(h)=="minecraft:air")){say(h,p,"神龛上方需要两格空气。");return Some(Flow::Cancel)}
  let mut spawned=None;
  let ok=h.transaction(|h,_|{
   if !creative&&!l.set_health(h,0.25){return Err(())}
   let m=level.spawn_mob(h,super::MAID,[pos[0]as f64+0.5,pos[1]as f64+1.,pos[2]as f64+0.5],SpawnReason::MobSummoned).ok_or(())?;
   spawned=Some(m);super::maid_film::restore(h,m,p,&info)?;
   FILM.set(h,holder,Compound::new()).map_err(|_|())
  }).is_ok();
  if !ok{if let Some(m)=spawned{let _=m.discard(h);}if !creative{let _=l.set_health(h,hp);}}
  say(h,p,if ok{"神龛复活女仆成功。"}else{"复活失败，胶片已保留。"});return Some(Flow::Cancel)
 }
 let Some(stack)=e.click.stack.filter(|s|s.item().id(h)==super::maid_film::KEY)else{say(h,p,"将属于自己的女仆胶片放入神龛。");return Some(Flow::Cancel)};
 let Some(info)=super::maid_film::data(h,stack)else{say(h,p,"胶片没有女仆数据。");return Some(Flow::Cancel)};
 if super::maid_items::str_tag(&info,"owner").as_deref()!=Some(&format!("{:032x}",p.uuid())){say(h,p,"胶片不属于你。");return Some(Flow::Cancel)}
 let mut s=stack.clone();s.set_count(1).ok()?;let n=s.to_nbt(h)?;
 let escrow=[("film".into(),Tag::Compound(n)),("dimension".into(),Tag::String(dim.as_str().into())),("x".into(),Tag::Int(pos[0])),("y".into(),Tag::Int(pos[1])),("z".into(),Tag::Int(pos[2]))].into();
 let place=ItemPlace::Strict(Box::new(ItemPlace::PlayerHand{player:p.uuid(),hand:Hand::Main}));
 let ok=h.transaction(|h,tx|{if place.extract(h,tx,&ItemResource::of(stack),1)!=1{return Err(())}FILM.set(h,holder,escrow).map_err(|_|())}).is_ok();
 say(h,p,if ok{"胶片已放入，空手右键复活。"}else{"无法放入胶片。"});Some(Flow::Cancel)
}
