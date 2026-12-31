//! Original dyeable two-block maid bed. Native NCLR sleeping uses the
//! registered *_bed state, so occupancy and actual mob sleep remain native.
use mod_api::*;
use std::sync::{Mutex,OnceLock};
pub const ID:&str="touhou_little_maid:maid_bed";
const COLORS:[(i32,&str);7]=[(0,"white"),(15,"black"),(4,"yellow"),(11,"blue"),(13,"green"),(10,"purple"),(6,"pink")];
const PINK:i32=6;
static KEY:OnceLock<ItemKey>=OnceLock::new();
static MESH:Mutex<Option<[ModelRef;7]>>=Mutex::new(None);
static BROKEN:Mutex<Vec<(LevelRef,[i32;3])>>=Mutex::new(Vec::new());
fn index(color:i32)->Option<usize>{COLORS.iter().position(|(c,_)|*c==color)}
fn color(d:&Compound)->Option<i32>{super::maid_items::int_tag(d,"BedColor").filter(|n|index(*n).is_some())}
fn data(c:i32)->Compound{[("BedColor".into(),Tag::Int(c))].into()}
fn dye(id:&str)->Option<i32>{let n=id.strip_prefix("minecraft:")?.strip_suffix("_dye")?;COLORS.iter().find(|(_,name)|*name==n).map(|(c,_)|*c)}
fn stack_color(h:&dyn Host,s:&ItemStack)->i32{
    if let Some(Tag::Compound(d))=ItemResource::of(s).value(h,&ComponentId::new("minecraft:custom_data").unwrap()){color(&d).unwrap_or(PINK)}else{PINK}
}
fn stored(c:i32,key:ItemKey)->Option<ItemStack>{
    index(c)?;let mut s=ItemStack::of(key);
    s.set_components([("minecraft:custom_data".into(),Tag::Compound(data(c)))].into()).ok()?;Some(s)
}
pub fn tooltip(h:&dyn ClientHost,s:&ItemStack,lines:&mut Vec<(Text,u32)>){
    if s.item().id(h)==ID { let n=COLORS[index(stack_color(h,s)).unwrap_or(6)].1;
        lines.push((Text::translate("item.color",vec![Text::translate(&format!("color.minecraft.{n}"),vec![])]),0xffaaaaaa));
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Half {head:bool,face:&'static str}
fn direction(face:&str)->Option<[i32;2]>{Some(match face{"north"=>[0,-1],"south"=>[0,1],"west"=>[-1,0],"east"=>[1,0],_=>return None})}
fn facing(y:f32)->&'static str{match ((y.rem_euclid(360.)/90.+0.5).floor() as i32).rem_euclid(4){0=>"south",1=>"west",2=>"north",_=>"east"}}
fn offset(p:[i32;3],d:[i32;2])->[i32;3]{[p[0].saturating_add(d[0]),p[1],p[2].saturating_add(d[1])]}
fn other(p:[i32;3],half:Half)->[i32;3]{let [x,z]=direction(half.face).unwrap();offset(p,if half.head{[-x,-z]}else{[x,z]})}
fn half(h:&dyn Host,l:LevelRef,p:[i32;3])->Option<Half>{
    if !l.is_loaded(h,p){return None} let s=l.block_state(h,p)?;
    if s.block().id(h)!=ID{return None}
    let meta=h.block_states();let face=match s.property(&meta,"facing").ok().flatten()?{"north"=>"north","south"=>"south","west"=>"west","east"=>"east",_=>return None};
    let head=match s.property(&meta,"part").ok().flatten()?{"head"=>true,"foot"=>false,_=>return None};
    Some(Half{head,face})
}
fn head(h:&dyn Host,l:LevelRef,p:[i32;3])->Option<[i32;3]>{
    let q=half(h,l,p)?;let other_pos=other(p,q);
    if half(h,l,other_pos)!=Some(Half{head:!q.head,face:q.face}){return None}
    Some(if q.head{p}else{other_pos})
}
pub fn intact(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{head(h,l,p)==Some(p)}
fn space(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{
    l.is_loaded(h,p)&&l.block(h,p).is_some_and(|b|matches!(b.id(h).as_str(),"minecraft:air"|"minecraft:cave_air"|"minecraft:void_air"))&&support(h,l,p)
}
fn support(h:&dyn Host,l:LevelRef,p:[i32;3])->bool{
    l.block_face_sturdy(h,[p[0],p[1].saturating_sub(1),p[2]],BlockFace::Up,SupportType::Full)==Some(true)
}
fn flags()->BlockUpdateFlags{BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS}
pub fn models()->Vec<String>{COLORS.map(|(_,n)|format!("touhou_little_maid:block/maid_bed_{n}")).to_vec()}
pub fn refresh(h:&dyn ClientHost){
    let v:Vec<_>=models().iter().filter_map(|s|Identifier::parse_namespaced(s).and_then(|id|h.render_assets().model(&id).ok())).collect();
    *MESH.lock().unwrap_or_else(|e|e.into_inner())=v.try_into().ok();
}
pub struct Bed;
#[mod_api::horizon_part]
impl ItemPart for Bed{
    fn use_on(&self,side:HostSide<'_>,e:&mut UseOnEvent<'_>)->Option<InteractionResult>{
        let HostSide::Server(h)=side else{return Some(InteractionResult::Consume)};
        let p=h.player(e.player)?;let l=p.level(h)?;
        if e.hand!=Hand::Main||p.is_fake(h)!=Some(false)||p.is_spectator(h)!=Some(false)||e.face!=[0,1,0]||!matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Creative)){return Some(InteractionResult::Fail)}
        let foot=[e.pos[0],e.pos[1].saturating_add(1),e.pos[2]];
        let f=facing(p.entity().rotation(h)?[0]);let head_pos=other(foot,Half{head:false,face:f});
        if !space(h,l,foot)||!space(h,l,head_pos){return Some(InteractionResult::Fail)}
        let states=[(foot,h.block_state_id(&format!("{ID}[facing={f},part=foot,occupied=false]"))?),(head_pos,h.block_state_id(&format!("{ID}[facing={f},part=head,occupied=false]"))?)];
        let c=stack_color(h,e.stack);let creative=p.has_infinite_materials(h)==Some(true);
        let place=ItemPlace::Strict(Box::new(ItemPlace::PlayerHand{player:p.uuid(),hand:Hand::Main}));
        let mut applied=Vec::with_capacity(2);
        let ok=h.transaction(|h,tx|{
            if !creative && place.extract(h,tx,&ItemResource::of(e.stack),1)!=1{return Err(())}
            // Suppress neighbor notification until both halves exist. The
            // periodic integrity check and exact state verification guard half placement.
            for (q,s) in states {
                if !space(h,l,q){return Err(())}let old=l.block_state(h,q).ok_or(())?;
                if l.set_block(h,q,s,BlockUpdateFlags::CLIENTS)!=Ok(true){return Err(())}
                applied.push((q,old,s));
            }
            if !intact(h,l,head_pos){return Err(())}
            let be=h.block_entity(l,head_pos).ok_or(())?;let d=data(c);
            if be.replace_data(h,d.clone())!=Ok(true)&&be.data(h).as_ref()!=Some(&d){return Err(())}
            Ok::<(),()>(())
        }).is_ok();
        if !ok {
            for(q,old,made) in applied.into_iter().rev(){if l.block_state(h,q)==Some(made){let _=l.set_block(h,q,old,flags()|BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS);}}
        } else {let _=p.entity().play_sound(h,"minecraft:block.wood.place",1.,0.85);}
        Some(if ok{InteractionResult::SuccessServer}else{InteractionResult::Fail})
    }
}
pub fn click(h:&mut dyn ServerHost,e:&mut RightClickBlockEvent<'_>)->Option<Flow>{
    let p=h.player(e.click.player)?;let l=p.level(h)?;
    half(h,l,e.click.pos)?;
    // The original maid bed is not a vanilla player respawn/sleep bed.
    *e.cancellation_result=InteractionResult::SuccessServer;
    if p.is_fake(h)!=Some(false)||p.is_spectator(h)!=Some(false)||!matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Creative)){return Some(Flow::Cancel)}
    let Some(st)=e.click.stack else{return Some(Flow::Cancel)};
    let Some(c)=dye(&st.item().id(h)) else{return Some(Flow::Cancel)};
    let Some(q)=head(h,l,e.click.pos) else{return Some(Flow::Cancel)};
    let Some(be)=h.block_entity(l,q) else{return Some(Flow::Cancel)};
    let Some(mut d)=be.data(h) else{return Some(Flow::Cancel)};
    if color(&d).unwrap_or(PINK)==c{return Some(Flow::Cancel)}
    d.insert("BedColor".into(),Tag::Int(c));let creative=p.has_infinite_materials(h)==Some(true);
    let place=ItemPlace::Strict(Box::new(ItemPlace::PlayerHand{player:p.uuid(),hand:e.click.hand}));
    let _=h.transaction(|h,tx|{
        if !creative&&place.extract(h,tx,&ItemResource::of(st),1)!=1{return Err(())}
        if be.replace_data(h,d)!=Ok(true){return Err(())}Ok::<(),()>(())
    });
    Some(Flow::Cancel)
}
#[mod_api::horizon_part]
impl BlockPart for Bed {}
#[mod_api::horizon_part]
impl BlockEntityPart for Bed{
    fn block_entity_ticks(&self,_:&dyn Host,e:&mut BlockEntityTicksEvent<'_>){e.ticks=true}
    fn block_entity_update_tag(&self,e:&mut BlockEntityUpdateTagEvent<'_>)->Option<Compound>{Some(e.entity.nbt.clone())}
    fn pre_remove_side_effects(&self,l:&mut dyn LevelRandomHost,e:&mut PreRemoveSideEffectsEvent<'_>){
        if l.state_block(e.state)!=Some(ID){return}
        // Only the authoritative head has BedColor. The foot never drops
        // a second item, including deferred cleanup or incomplete placement.
        if let (Some(c),Some(k))=(color(&e.entity.nbt),KEY.get()){if let Some(s)=stored(c,*k){e.drops.push(s);}}
    }
    fn block_entity_tick(&self,h:&mut dyn ServerHost,e:&mut BlockEntityTickEvent<'_>){
        *e.reply=BlockEntityTickReply::Unchanged;
        let Some(l)=h.level(h.dimension())else{return};let p=e.pos;let Some(t)=l.game_time(h)else{return};
        if (t+p[0]as i64+3*p[2]as i64).rem_euclid(10)!=0{return}
        let Some(q)=half(h,l,p)else{return};let other_pos=other(p,q);
        if !l.is_loaded(h,other_pos){return}
        if head(h,l,p).is_none()||!support(h,l,p)||!support(h,l,other_pos){
            let mut pending=BROKEN.lock().unwrap_or_else(|e|e.into_inner());if pending.len()<128&&!pending.contains(&(l,p)){pending.push((l,p));}
        } else if !q.head {
            // Native sleep marks the head. Mirror occupancy to the foot like
            // source BlockMaidBed.updateShape; the head is authoritative.
            if let Some(hs)=l.block_state(h,other_pos){
                let meta=h.block_states();
                let occ=hs.property(&meta,"occupied").ok().flatten()==Some("true");
                if l.block_state(h,p).is_some_and(|s|(s.property(&meta,"occupied").ok().flatten()==Some("true"))!=occ){
                    if let Some(s)=h.block_state_id(&format!("{ID}[facing={},part=foot,occupied={occ}]",q.face)){let _=l.set_block(h,p,s,BlockUpdateFlags::CLIENTS);}
                }
            }
        }
    }
    fn block_entity_render_bounding_box(&self,_:&dyn ClientHost,e:&mut BlockEntityRenderBoundingBoxEvent<'_>){*e.bounds=[-1.5,-0.1,-1.5,2.5,1.4,2.5]}
    fn block_entity_view_distance(&self,_:&dyn ClientHost,e:&mut BlockEntityViewDistanceEvent<'_>){e.distance=32.}
    fn block_entity_submit(&self,h:&dyn ClientHost,e:&mut BlockEntitySubmitEvent<'_>){
        let Some(c)=color(&e.entity.nbt)else{return};
        if e.state.block().id(h)!=ID{return}
        let meta=h.block_states();if e.state.property(&meta,"part").ok().flatten()!=Some("head"){return}
        let y=match e.state.property(&meta,"facing").ok().flatten(){Some("south")=>0.,Some("west")=>-90.,Some("north")=>180.,Some("east")=>90.,_=>return};
        let Some(m)=*MESH.lock().unwrap_or_else(|e|e.into_inner())else{return};
        e.draw.push();e.draw.rotate_about([0.,1.,0.],y,[0.5,0.,0.5]);let _=e.draw.model(m[index(c).unwrap_or(6)],0xffffffff);e.draw.pop();
        // Color changes are dynamic; do not hold stale baked draw geometry.
    }
}
pub fn register(r:&mut dyn Registrar){
    let k=r.item_key(ID);let _=KEY.set(k);r.item_part(k,Bed);
    let ty=r.block_entity_type("maid_bed").blocks(&[ID]).build();let _=r.block_entity_part(&ty,Bed);
}
pub fn reset(){BROKEN.lock().unwrap_or_else(|e|e.into_inner()).clear()}
pub fn maintain(h:&mut dyn ServerHost,l:LevelRef){
    let points={let mut b=BROKEN.lock().unwrap_or_else(|e|e.into_inner());let mut points=Vec::new();b.retain(|&(level,p)|if level==l{points.push(p);false}else{true});points};
    for p in points{
        let Some(q)=half(h,l,p)else{continue};let other_pos=other(p,q);
        if !l.is_loaded(h,other_pos){continue}
        if head(h,l,p).is_none()||!support(h,l,p)||!support(h,l,other_pos){let _=l.destroy_block(h,p,false,None,false);}
    }
}
#[test]fn original_facing_two_halves_and_dye_ids(){
    for (n,face) in ["south","west","north","east"].iter().enumerate(){
        assert_eq!(facing(n as f32*90.),*face);
        let p=[-16,64,15];let q=other(p,Half{head:false,face});assert_ne!(p,q);assert_eq!(other(q,Half{head:true,face}),p);
    }
    assert_eq!(COLORS.map(|(_,n)|dye(&format!("minecraft:{n}_dye"))),COLORS.map(|(c,_)|Some(c)));
    assert_eq!(dye("minecraft:red_dye"),None);assert_eq!(dye("other:pink_dye"),None);
    assert_eq!(color(&data(PINK)),Some(PINK));assert_eq!(color(&data(14)),None);
}
#[test]fn color_is_carried_in_real_native_stack_and_head_only_data(){
    use mod_api::prelude::ItemsHost;
    let mut h=mod_api::testing::FakeHost::new();let id=Identifier::parse_namespaced(ID).unwrap();
    h.registries.resolve_items([id.clone()]).unwrap();let key=h.item_key(&id).unwrap();
    assert_eq!(stack_color(&h,&ItemStack::of(key)),PINK);
    for (c,_) in COLORS{assert_eq!(stack_color(&h,&stored(c,key).unwrap()),c)}
    assert!(stored(14,key).is_none());assert!(color(&Compound::new()).is_none());
}
