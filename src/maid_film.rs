//! 胶片：女仆死亡时把她的名字、模型、好感度、工作模式打进胶片里。
//! 复活的方块（祭坛/神龛）建好后，直接读胶片里的 maid 复合标签即可还原。
use mod_api::*;
use super::maid_inventory;

pub const KEY:&str="touhou_little_maid:film";

pub fn make(host:&mut dyn ServerHost,e:EntityRef)->Option<ItemStack>{
    let key=host.item_key(&Identifier::parse_namespaced(KEY)?)?;
    let id=e.id();
    let name=e.name(host).map(|n|n.to_string()).unwrap_or_default();
    let mut maid=Compound::new();
    maid.insert("name".into(),Tag::String(name.as_str().into()));
    maid.insert("favor".into(),Tag::Int(maid_inventory::favor(host,id)));
    maid.insert("work".into(),Tag::Int(maid_inventory::work_mode(host,id) as i32));
    maid.insert("shift".into(),Tag::Int(super::maid_schedule::chosen(host,id)));
    if let Some(d)=super::maid_items::SCHEDULE.get_existing(host,Holder::Entity(id)).ok().flatten(){maid.insert("schedule".into(),Tag::Compound(d));}
    if let Some(d)=maid_inventory::HOME.get_existing(host,Holder::Entity(id)).ok().flatten(){maid.insert("home".into(),Tag::Compound(d));}
    maid.insert("pickup".into(),Tag::Int(maid_inventory::pickup(host,id) as i32));
    let model=super::skins::chosen(host,id);maid.insert("model".into(),Tag::Int(model));maid.insert("skin".into(),Tag::String(super::skins::name(model).into()));
    maid.insert("uuid".into(),Tag::String(id.to_string().as_str().into()));
    maid.insert("owner".into(),Tag::String(format!("{:032x}",super::owner_id(host,id)?).as_str().into()));
    if let Some(identity)=super::maid_items::identity(host,e){maid.insert("identity".into(),Tag::String(identity.as_str().into()));}
    if let Some(at)=e.position(host){
        for (i,v) in at.iter().enumerate(){maid.insert(format!("pos{i}").as_str().into(),Tag::Int(v.floor() as i32));}
    }
    if let Some(dim)=e.level(host).and_then(|l|l.dimension().id(host)){maid.insert("dimension".into(),Tag::String(dim.as_str().into()));}
    let mut root=Compound::new();
    root.insert("maid".into(),Tag::Compound(maid));
    let mut stack=ItemStack::of(key);
    let _=stack.set_components([("minecraft:custom_data".into(),Tag::Compound(root))].into());
    Some(stack)
}

/// 死亡掉落：在原位生成胶片，位置取女仆脚下。
pub fn drop_on_death(host:&mut dyn ServerHost,e:EntityRef){
    let Some(stack)=make(host,e) else {return};
    let Some(pos)=e.position(host) else {return};
    let Some(level)=e.level(host) else {return};
    let _=level.spawn_item(host,pos[0],pos[1]+0.2,pos[2],stack,10);
}

pub fn data(host:&dyn Host,stack:&ItemStack)->Option<Compound>{
    let tag=ItemResource::of(stack).value(host,&ComponentId::new("minecraft:custom_data")?)?;
    let Tag::Compound(root)=tag else {return None};
    match root.get(&"maid".into()){Some(Tag::Compound(d))=>Some(d.clone()),_=>None}
}

fn text(v:&str)->Text{Text::literal(v.to_string())}
fn tr(k:&str,args:Vec<Text>)->Text{Text::translate(format!("nclr.touhou_little_maid.{k}"),args)}

/// 悬停信息：谁、什么模型、多少好感。
pub fn tooltip(host:&dyn Host,stack:&ItemStack,lines:&mut Vec<(Text,u32)>){
    let Some(d)=data(host,stack) else {
        lines.push((tr("film_no_data",vec![]),0xff808080));
        return
    };
    let get=|k:&str|match d.get(&k.into()){
        Some(Tag::String(v))=>Some(v.to_string_lossy()),
        Some(Tag::Int(v))=>Some(v.to_string()),
        _=>None,
    };
    if let Some(n)=get("name").filter(|n|!n.is_empty()){
        lines.push((tr("film_maid",vec![text(&n)]),0xff9c9c9c));
    }
    if let Some(s)=get("skin").filter(|s|!s.is_empty()){
        lines.push((tr("film_skin",vec![text(&s)]),0xff9c9c9c));
    }
    if let Some(f)=get("favor"){
        lines.push((tr("film_favor",vec![text(&f)]),0xff9c9c9c));
    }
    lines.push((tr("film_revive_tip",vec![]),0xff808080));
}

pub fn restore(h:&mut dyn ServerHost,e:EntityRef,p:PlayerRef,d:&Compound)->Result<(),()> {
 let holder=Holder::Entity(e.id());
 super::OWNER.set(h,holder,format!("{:032x}",p.uuid())).map_err(|_|())?;
 super::skins::MODEL.set(h,holder,super::maid_items::int_tag(d,"model").unwrap_or(0).clamp(0,super::skins::MAX_MODEL)).map_err(|_|())?;
 super::maid_schedule::SHIFT.set(h,holder,super::maid_items::int_tag(d,"shift").unwrap_or(2).clamp(0,2)).map_err(|_|())?;
 if let Some(Tag::Compound(s))=d.get(&"schedule".into()){super::maid_items::SCHEDULE.set(h,holder,s.clone()).map_err(|_|())?;}
 if let Some(Tag::Compound(s))=d.get(&"home".into()){maid_inventory::HOME.set(h,holder,s.clone()).map_err(|_|())?;}
 maid_inventory::PICKUP.set(h,holder,super::maid_items::int_tag(d,"pickup")!=Some(0)).map_err(|_|())?;
 let favor=super::maid_items::int_tag(d,"favor").unwrap_or(0).clamp(0,384);
 maid_inventory::FAVOR.set(h,holder,favor).map_err(|_|())?;maid_inventory::update_favor_attributes(h,e,favor);
 if let Some(l)=h.living(e){if let Some(max)=l.max_health(h){let _=l.set_health(h,max);}}
 let work=super::maid_items::int_tag(d,"work").unwrap_or(0).clamp(0,25);
 maid_inventory::WORK.set(h,holder,work).map_err(|_|())?;
 maid_inventory::ATTACK.set(h,holder,(3..=7).contains(&work)).map_err(|_|())?;
 if let Some(n)=super::maid_items::str_tag(d,"name"){e.set_custom_name(h,Some(Text::literal(n))).map_err(|_|())?;}
 Ok(())
}
