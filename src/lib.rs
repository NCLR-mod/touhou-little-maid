mod give;
mod altar;
mod altar_recipes;
mod original_loot;
mod fairy;
mod fairy_danmaku;
mod scarecrow;
mod snack_cabinet;
mod maid_snack;
mod maid_joy;
mod maid_pickup;
mod maid_experience_plan;
mod maid_experience_death;
mod gift_box;
mod shrine;
mod tombstone;
mod chair;
mod skins;
mod log;
mod range;
mod rockets;
mod tridents;
mod fishing;
mod ranged_ai;
mod melee;
mod maid_items;
mod maid_schedule;
mod maid_follow;
mod fox_scroll;
mod fox_scroll_ui;
mod maid_panic;
mod maid_swim;
mod maid_recovery;
mod maid_inventory;
mod maid_bag_rules;
mod maid_screen;
mod maid_work;
mod maid_craft;
mod maid_cook;
mod maid_brew;
mod maid_oven;
mod maid_tank;
mod maid_film;
mod maid_animals;
mod extinguishing;
mod maid_board;
mod physical_gomoku;
mod physical_picnic;
mod maid_bed;
mod maid_beacon;
mod maid_beacon_ui;
mod speech;
mod voice_clips;
mod maid_subconfig;
mod rig;
mod maid_backpack_render;
use mod_api::*;
use std::sync::{Arc, Mutex, OnceLock};
use std::collections::{HashMap,HashSet};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

// The original Taisho model is split at its actual root-bone pivots. One native
// baked draw per root preserves box geometry and per-face UVs without streaming
// hundreds of individual quads across the WASM boundary every frame.
const PARTS: [&str; 9] = [
    "taisho_head", "taisho_eyes", "taisho_armleft", "taisho_armright",
    "taisho_legleft", "taisho_legright", "taisho_body", "taisho_tail", "taisho_sit",
];
static ACCESSORY_EVENTS: Mutex<Option<HashMap<u32,Vec<&'static str>>>> = Mutex::new(None);
static PROTECTION: Mutex<Option<HashMap<u32,HashSet<&'static str>>>> = Mutex::new(None);
static WINE_FOX: Mutex<Option<[ModelRef; 9]>> = Mutex::new(None);
static BAKES: AtomicU32 = AtomicU32::new(0);
static DRAW_OK: AtomicU32 = AtomicU32::new(0);
static DRAW_ERR: AtomicU32 = AtomicU32::new(0);
static TICKS: AtomicU32 = AtomicU32::new(0);
static MOVES: AtomicU32 = AtomicU32::new(0);
static SEEN: Mutex<Option<HashSet<u32>>> = Mutex::new(None);
static CLIENT_WAIT: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

fn model_handle() -> Option<[ModelRef; 9]> {
    *WINE_FOX.lock().unwrap_or_else(|e| e.into_inner())
}
/// 默认女仆模型的取用失败次数：失败就别每 20 tick 重来一次，
/// 每一次都是一个可能撞穿 500 tick 预算的重活（撞穿会把整组模组拖死）。
static MODEL_FAILS: AtomicU32 = AtomicU32::new(0);

fn refresh_model(host: &dyn ClientHost) -> Option<[ModelRef; 9]> {
    let mut handles = Vec::with_capacity(PARTS.len());
    for name in PARTS {
        let id = Identifier::parse_namespaced(&format!("touhou_little_maid:maid/{name}"))?;
        match host.render_assets().model(&id) {
            Ok(handle) => handles.push(handle),
            Err(e) => {
                *WINE_FOX.lock().unwrap_or_else(|e| e.into_inner()) = None;
                MODEL_FAILS.fetch_add(1, Relaxed);
                log::crumb(host, &format!("model {name} err: {e:?}"));
                return None;
            }
        }
    }
    let model = handles.try_into().ok();
    *WINE_FOX.lock().unwrap_or_else(|e| e.into_inner()) = model;
    model
}

// Original WineFoxModel Blockbench walk rotation keyframes (upper limbs).
const LEFTARM: &[(f32,[f32;3])] = &[
    (0.00000, [25.29399,-10.24850,-0.75978]),
    (0.04170, [23.61938,-10.40962,-0.83907]),
    (0.08330, [20.88157,-10.73079,-0.77137]),
    (0.12500, [17.29793,-11.12229,-0.56332]),
    (0.16670, [13.07793,-11.55170,-0.22387]),
    (0.20830, [8.42933,-12.00187,0.23507]),
    (0.29170, [-1.29319,-12.92091,1.44204]),
    (0.33330, [-5.89990,-13.37108,2.13886]),
    (0.37500, [-9.98153,-13.80049,2.84663]),
    (0.41670, [-13.21799,-14.19199,3.50582]),
    (0.45830, [-15.21975,-14.51316,4.02780]),
    (0.50000, [-15.49599,-14.67428,4.27389]),
    (0.54170, [-13.73997,-14.51316,4.14798]),
    (0.58330, [-10.46103,-14.19199,3.78460]),
    (0.62500, [-6.16917,-13.80049,3.28724]),
    (0.66670, [-1.27208,-13.37108,2.72257]),
    (0.75000, [9.02841,-12.46139,1.55833]),
    (0.79170, [13.87428,-12.00187,1.01336]),
    (0.83330, [18.18318,-11.55170,0.51770]),
    (0.87500, [21.71816,-11.12229,0.08402]),
    (0.91670, [24.24401,-10.73079,-0.27808]),
    (0.95830, [25.52021,-10.40962,-0.56122]),
    (1.00000, [25.29399,-10.24850,-0.75978]),
];
const RIGHTARM: &[(f32,[f32;3])] = &[
    (0.00000, [-15.49599,14.67428,-4.27389]),
    (0.04170, [-13.73997,14.51316,-4.14798]),
    (0.08330, [-10.46103,14.19199,-3.78460]),
    (0.12500, [-6.16917,13.80049,-3.28724]),
    (0.16670, [-1.27208,13.37108,-2.72257]),
    (0.25000, [9.02841,12.46139,-1.55833]),
    (0.29170, [13.87428,12.00187,-1.01336]),
    (0.33330, [18.18318,11.55170,-0.51770]),
    (0.37500, [21.71816,11.12229,-0.08402]),
    (0.41670, [24.24401,10.73079,0.27808]),
    (0.45830, [25.52021,10.40962,0.56122]),
    (0.50000, [25.29399,10.24850,0.75978]),
    (0.54170, [23.61938,10.40962,0.83907]),
    (0.58330, [20.88157,10.73079,0.77137]),
    (0.62500, [17.29793,11.12229,0.56332]),
    (0.66670, [13.07793,11.55170,0.22387]),
    (0.70830, [8.42933,12.00187,-0.23507]),
    (0.79170, [-1.29319,12.92091,-1.44204]),
    (0.83330, [-5.89990,13.37108,-2.13886]),
    (0.87500, [-9.98153,13.80049,-2.84663]),
    (0.91670, [-13.21799,14.19199,-3.50582]),
    (0.95830, [-15.21975,14.51316,-4.02780]),
    (1.00000, [-15.49599,14.67428,-4.27389]),
];
const LEFTLEG: &[(f32,[f32;3])] = &[
    (0.00000, [-27.47911,1.05627,1.26603]),
    (0.04170, [-27.55693,0.89687,1.64028]),
    (0.08330, [-26.18492,0.76592,1.66156]),
    (0.12500, [-23.45979,0.70976,1.17327]),
    (0.16670, [-19.98976,0.73949,0.58613]),
    (0.20830, [-14.15436,0.73097,0.31245]),
    (0.25000, [-5.88559,0.59835,0.09125]),
    (0.29170, [2.10836,0.47075,-0.05684]),
    (0.33330, [8.00334,0.42260,-0.09368]),
    (0.37500, [13.00256,0.36094,-0.10131]),
    (0.41670, [18.15021,0.16060,-0.14293]),
    (0.45830, [21.39564,-0.01573,-0.13322]),
    (0.50000, [22.49507,-0.07303,0.02898]),
    (0.54170, [22.50267,-0.08760,0.28071]),
    (0.58330, [21.52366,-0.09837,0.37898]),
    (0.62500, [18.92016,-0.12029,0.26993]),
    (0.66670, [14.99471,-0.17369,-0.01520]),
    (0.70830, [10.03151,-0.32823,-0.39053]),
    (0.75000, [3.97397,-0.59048,-0.67433]),
    (0.79170, [-2.81424,-0.82035,-0.68091]),
    (0.83330, [-9.98673,-0.90794,-0.56815]),
    (0.87500, [-16.77555,-0.58253,-0.38857]),
    (0.91670, [-22.17271,0.24293,0.04450]),
    (0.95830, [-25.77437,0.93312,0.71637]),
    (1.00000, [-27.47911,1.05627,1.26603]),
];
const RIGHTLEG: &[(f32,[f32;3])] = &[
    (0.00000, [22.49507,0.07303,-0.02898]),
    (0.04170, [22.50267,0.08760,-0.28071]),
    (0.08330, [21.52366,0.09837,-0.37898]),
    (0.12500, [18.92016,0.12029,-0.26993]),
    (0.16670, [14.99471,0.17369,0.01520]),
    (0.20830, [10.03151,0.32823,0.39053]),
    (0.25000, [3.97397,0.59048,0.67433]),
    (0.29170, [-2.81424,0.82035,0.68091]),
    (0.33330, [-9.98673,0.90794,0.56815]),
    (0.37500, [-16.77555,0.58253,0.38857]),
    (0.41670, [-22.17271,-0.24293,-0.04450]),
    (0.45830, [-25.77437,-0.93312,-0.71637]),
    (0.50000, [-27.47911,-1.05627,-1.26603]),
    (0.54170, [-27.55693,-0.89687,-1.64028]),
    (0.58330, [-26.18492,-0.76592,-1.66156]),
    (0.62500, [-23.45979,-0.70976,-1.17327]),
    (0.66670, [-19.98976,-0.73949,-0.58613]),
    (0.70830, [-14.15436,-0.73097,-0.31245]),
    (0.75000, [-5.88559,-0.59835,-0.09125]),
    (0.79170, [2.10836,-0.47075,0.05684]),
    (0.83330, [8.00334,-0.42260,0.09368]),
    (0.87500, [13.00256,-0.36094,0.10131]),
    (0.91670, [18.15021,-0.16060,0.14293]),
    (0.95830, [21.39564,0.01573,0.13322]),
    (1.00000, [22.49507,0.07303,-0.02898]),
];

fn sample(keys: &[(f32,[f32;3])], t: f32, amount: f32) -> [f32;3] {
    let pair = keys.windows(2).find(|p| t<=p[1].0).unwrap_or(&keys[keys.len()-2..]);
    let frac = ((t-pair[0].0)/(pair[1].0-pair[0].0)).clamp(0.,1.);
    std::array::from_fn(|i| (pair[0].1[i]+(pair[1].1[i]-pair[0].1[i])*frac)*amount)
}
fn joint(draw: &mut dyn BlockEntityDrawContext, pivot: [f32;3], angles: [f32;3]) {
    // Blockbench -> NCLR (+z forward, +x left, +y up). Uniform 1/24 scale.
    draw.translate([-pivot[0]/24.,pivot[1]/24.,-pivot[2]/24.]);
    if angles[2] != 0.0 { draw.rotate_about([0.,0.,1.], -angles[2], [0.;3]); }
    if angles[1] != 0.0 { draw.rotate_about([0.,1.,0.], angles[1], [0.;3]); }
    if angles[0] != 0.0 { draw.rotate_about([1.,0.,0.], -angles[0], [0.;3]); }
}
fn part(draw: &mut dyn BlockEntityDrawContext, handle: ModelRef, pivot: [f32;3], angles: [f32;3]) -> Result<(), ModelError> {
    draw.push();
    joint(draw,pivot,angles);
    let result = draw.model(handle,0xFFFFFFFF);
    draw.pop();
    result
}
fn render_taisho(entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext, h: [ModelRef;9]) -> Result<(),ModelError> {
    let age = entity.age;
    let speed = entity.living.map_or(0., |s| s.walk_animation_speed).clamp(0.,1.);
    let step = entity.living.map_or(0., |s| s.walk_animation_pos);
    let t=(step*0.67/std::f32::consts::TAU).rem_euclid(1.);
    let body_yaw=entity.living.map_or(entity.yaw, |s| s.body_rot);
    let head_yaw=entity.living.map_or(0., |s| s.y_rot);
    let pitch=entity.living.map_or(entity.pitch, |s| s.x_rot);
    if speed>0.02 { MOVES.fetch_add(1,Relaxed); }
    draw.translate([0.,0.001,0.]);
    draw.rotate_about([0.,1.,0.],-body_yaw,[0.;3]);
    SEEN.lock().unwrap_or_else(|e|e.into_inner()).get_or_insert_with(HashSet::new).insert(entity.id);
    if CLIENT_WAIT.lock().unwrap_or_else(|e|e.into_inner()).as_ref().is_some_and(|s|s.contains(&entity.id)) {
        return draw.model(h[8],0xFFFFFFFF);
    }

    draw.push();
    joint(draw,[0.,30.7,0.],[-pitch,-head_yaw,0.]);
    let mut result=draw.model(h[0],0xFFFFFFFF);
    if result.is_ok() {
        draw.push();
        joint(draw,[0.,3.,0.],[0.;3]);
        let phase=(age+(entity.id%10) as f32).rem_euclid(60.);
        let blink=if phase>55. { ((phase-57.5).abs()/2.5).max(0.12) } else { 1. };
        draw.scale([1.,blink,1.]);
        result=draw.model(h[1],0xFFFFFFFF);
        draw.pop();
    }
    draw.pop();
    result?;
    part(draw,h[2],[-3.25,29.1,0.],sample(LEFTARM,t,speed))?;
    part(draw,h[3],[3.25,29.1,0.],sample(RIGHTARM,t,speed))?;
    part(draw,h[4],[-2.4,18.95,0.],sample(LEFTLEG,t,speed))?;
    part(draw,h[5],[2.4,18.95,0.],sample(RIGHTLEG,t,speed))?;
    part(draw,h[6],[0.,0.,0.],[0.;3])?;
    part(draw,h[7],[0.,21.93221,1.63069],[(age*0.2).sin()*2.86,0.,(age*0.2).cos()*5.73])?;
    Ok(())
}
struct WineFoxRenderer;
impl EntityRenderer for WineFoxRenderer {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        SEEN.lock().unwrap_or_else(|e|e.into_inner()).get_or_insert_with(HashSet::new).insert(entity.id);
        draw.push();let sleeping=maid_schedule::sleep_transform(entity,draw);

        let Some(models) = model_handle() else {
            DRAW_ERR.fetch_add(1, Relaxed);
            // Returning Err disables this type's renderer until a resource reload.
            // Baking can finish after the first entity frame; keep the renderer alive.
            draw.pop();return Ok(());
        };
        let wait=CLIENT_WAIT.lock().unwrap_or_else(|e|e.into_inner()).as_ref().is_some_and(|s|s.contains(&entity.id));
        SEEN.lock().unwrap_or_else(|e|e.into_inner()).get_or_insert_with(HashSet::new).insert(entity.id);
        if entity.living.is_some_and(|s|s.walk_animation_speed>0.02) && rig::ready() {MOVES.fetch_add(1,Relaxed);}
        let result = rig::render(entity,wait&&!sleeping,draw).unwrap_or_else(||render_taisho(entity, draw, models));
        draw.pop();
        match result {
            Ok(()) => { DRAW_OK.fetch_add(1, Relaxed); Ok(()) }
            Err(_) => { DRAW_ERR.fetch_add(1, Relaxed); Ok(()) }
        }
    }
}

// A per-player, per-world receipt, retained through death.
static GUIDE_RECEIVED:AttachmentType<bool>=AttachmentType{
 namespace:"touhou_little_maid",name:"guide_received",default:||false,
 codec:Some(AttachmentCodec{
  encode:|v|Ok([("received".into(),Tag::Byte(i8::from(*v)))].into()),
  decode:|d|match d.get(&"received".into()){Some(Tag::Byte(v))=>Ok(*v!=0),_=>Err(AttachmentError::Decode)}
 }),copy_on_death:true,sync:false
};
const GUIDE_SNBT:&str=r###"{id:"minecraft:written_book",count:1,components:{"minecraft:written_book_content":{title:{raw:"车万女仆手册"},author:"车万女仆",pages:[{raw:"车万女仆手册\n\n欢迎来到东方世界！\n这本手册介绍如何\n召唤与照顾酒狐。\n\n翻页查看玩法。"},{raw:"一、结识酒狐\n\n使用女仆刷怪蛋\n召唤酒狐。\n\n手持蛋糕右键她，\n即可尝试驯服。\n驯服后成为主人。"},{raw:"二、管理界面\n\n空手右键自己的\n酒狐，打开管理\n界面。\n\n选择跟随、站立或\n坐下休息。\n潜行右键切换休息。"},{raw:"三、装备与背包\n\n在管理界面放入\n护甲、手持物品和\n饰品。\n\n手持护甲右键她\n也可直接装备。\n\n手持女仆背包右键\n可为她装备背包。"},{raw:"四、饮食与恢复\n\n受伤时手持食物\n右键酒狐即可喂食。\n\n她也会从已装备的\n背包中寻找食物。\n食物可恢复生命。\n\n平时她也会缓慢回血。"},{raw:"五、其他提示\n\n管理界面可预览\n声音。禁言饰品可\n关闭酒狐语音。\n\n创造模式的车万\n女仆分类可找到\n模组物品。\n\n部分工作与道具\n功能仍在移植中。"}]}}}"###;

const MAID: &str = "touhou_little_maid:maid";
const CAKE: &str = "minecraft:cake";
const TAMING_ITEMS: &str = "touhou_little_maid:maid_tamed_item";

static OWNER: AttachmentType<String> = AttachmentType {
    namespace: "touhou_little_maid",
    name: "owner",
    default: String::new,
    codec: Some(AttachmentCodec {
        encode: |value| Ok([("uuid".into(), Tag::String(value.as_str().into()))].into()),
        decode: |data| match data.get(&"uuid".into()) {
            Some(Tag::String(value)) => Ok(value.to_string_lossy()),
            _ => Err(AttachmentError::Decode),
        },
    }),
    copy_on_death: false,
    sync: false,
};

// Persist the original shift-right-click wait command independently from ownership.
static WAIT: AttachmentType<bool> = AttachmentType {
    namespace: "touhou_little_maid", name: "waiting", default: || false,
    codec: Some(AttachmentCodec {
        encode: |v| Ok([("waiting".into(),Tag::Byte(i8::from(*v)))].into()),
        decode: |d| match d.get(&"waiting".into()) { Some(Tag::Byte(v))=>Ok(*v!=0),_=>Err(AttachmentError::Decode) },
    }), copy_on_death: false, sync: true,
};
const MAID_NAME: &str = "entity.touhou_little_maid.maid";
/// 女仆判定：优先看钩子给的 kind，再按实体真实类型兜底。
/// 模板实体（"template": "minecraft:wandering_trader"）在部分路径上 event.kind 可能不是我们自己声明的 id，
/// 只按 kind 比较会让整套女仆逻辑静默失效（右键落到原版商人交易）。
fn event_kind(host:&dyn Host,kind:&str,entity:u32)->String{
    // A native living template may report its vanilla id on a hook. Never
    // replace a confirmed mod id; otherwise inspect the actual entity id.
    if kind.starts_with("touhou_little_maid:"){return kind.to_owned()}
    host.entity(entity).and_then(|e|e.kind(host)).map(|k|k.id(host))
        .filter(|k|k.starts_with("touhou_little_maid:")).unwrap_or_else(||kind.to_owned())
}
fn maid_here(host:&mut dyn ServerHost,kind:&str,entity:u32)->bool{
    event_kind(host,kind,entity)==MAID
}

static SUBS_EI:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
static JOIN_LOG:AtomicU32=AtomicU32::new(0);

fn ui(k:&str)->Text { Text::translate(format!("nclr.touhou_little_maid.{k}"),vec![]) }
fn owner_id(host:&mut dyn ServerHost,id:u32)->Option<u128> {
    OWNER.get_existing(host,Holder::Entity(id)).ok().flatten().and_then(|s|u128::from_str_radix(&s,16).ok())
}
fn waiting(host:&mut dyn ServerHost,id:u32)->bool { WAIT.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or(false) }
fn toggle_wait(host:&mut dyn ServerHost,entity:EntityRef,player:PlayerRef) {
    let wait=!waiting(host,entity.id());
    let _=maid_inventory::STAND.set(host,Holder::Entity(entity.id()),false);
    let _=maid_inventory::ATTACK.set(host,Holder::Entity(entity.id()),false);
    let _=maid_inventory::WORK.set(host,Holder::Entity(entity.id()),0);
    if WAIT.set(host,Holder::Entity(entity.id()),wait).is_err(){return;}
    if let Some(m)=host.mob(entity) {
        m.stop(host);
        m.set_target(host,None);
        m.set_no_ai(host,false);
    }
    entity.play_sound(host,"minecraft:entity.item.pickup",0.2,1.7);
    let _=player.action_bar(host,ui(if wait {"wait_feedback"} else {"follow_feedback"}));
}
#[derive(Clone,Copy)]
struct MaidMenu { window:i32, entity:EntityRef, entity_uuid:Option<u128>, page:usize, bag_page:usize, selected:Option<usize>, view:usize }
#[derive(Default)]
struct MaidPort {
    heart: OnceLock<ParticleKey>,
    heal_particle: OnceLock<ParticleKey>,
    totem_particle: OnceLock<ParticleKey>,
    trail: OnceLock<ParticleKey>,
    magic: OnceLock<ParticleKey>,
    sweep: OnceLock<ParticleKey>,
    maids: Arc<Mutex<HashMap<u32,(EntityRef,String)>>>,
    menus: Mutex<HashMap<u128,MaidMenu>>,
    hurt_pause: Mutex<HashMap<u32,u8>>,
    work_targets: Mutex<HashMap<u32,[i32;3]>>,
    animal_targets: Mutex<HashMap<u32,EntityRef>>,
}

#[mod_api::horizon_mod]
impl Hooks for MaidPort {
    fn register_configs(&self,_:HostSide<'_>,event:&mut RegisterConfigsEvent<'_>){maid_bag_rules::register(event);}
    fn config_loading(&self,side:HostSide<'_>,event:&mut ConfigLoadingEvent<'_>){if matches!(side,HostSide::Server(_)){maid_bag_rules::load(event.config);}}
    fn config_reloading(&self,side:HostSide<'_>,event:&mut ConfigReloadingEvent<'_>){if matches!(side,HostSide::Server(_)){maid_bag_rules::reload(event.config);}}
    fn config_unloading(&self,_:&mut dyn ServerHost,event:&mut ConfigUnloadingEvent<'_>){maid_bag_rules::unload(event.config);}
    fn standalone_models(&self, _: &RegistrationContext, event: &mut StandaloneModelsEvent<'_>) {
        for name in PARTS { event.models.push(format!("touhou_little_maid:maid/{name}")); }
        event.models.extend(rig::names());
        event.models.extend(maid_backpack_render::models());
        event.models.extend(speech::models());
        event.models.extend(fairy::models());
        event.models.extend(gift_box::models());
        event.models.extend(tombstone::models());
        event.models.extend(chair::models());
        event.models.extend(physical_gomoku::models());
        event.models.extend(physical_picnic::models());
        event.models.extend(maid_bed::models());

        event.models.extend(altar::models());
    }

    fn register_entity_renderers(&self, _: &RegistrationContext, event: &mut RegisterEntityRenderersEvent<'_>) {
        event.renderers.register(MAID.into(), Arc::new(WineFoxRenderer));
        event.renderers.register(fairy::FAIRY.into(),Arc::new(fairy::FairyRenderer));
        event.renderers.register(gift_box::KIND.into(),Arc::new(gift_box::Renderer));
        event.renderers.register(tombstone::KIND.into(),Arc::new(tombstone::Renderer));
        event.renderers.register(chair::KIND.into(),Arc::new(chair::Renderer));
        event.renderers.register(maid_joy::KIND.into(),Arc::new(maid_joy::Renderer));
    }

    fn model_baking_completed(&self, host: &mut dyn ClientHost, _: &mut ModelBakingCompletedEvent) {
        BAKES.fetch_add(1, Relaxed);
        refresh_model(host);
        rig::refresh(host);maid_backpack_render::refresh(host);
        speech::refresh(host);
        fairy::refresh(host);
        gift_box::refresh(host);
        tombstone::refresh(host);
        chair::refresh(host);
        physical_gomoku::refresh(host);
        physical_picnic::refresh(host);
        maid_bed::refresh(host);
        altar::reset_display();
    }

    fn client_setup(&self, host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
        refresh_model(host);
        rig::refresh(host);maid_backpack_render::refresh(host);
        speech::refresh(host);
        fairy::refresh(host);
        gift_box::refresh(host);
        tombstone::refresh(host);
        chair::refresh(host);
        physical_gomoku::refresh(host);
        physical_picnic::refresh(host);
        maid_bed::refresh(host);
        altar::reset_display();
    }

    fn client_resources_reloaded(&self, host: &mut dyn ClientHost, _: &mut ClientResourcesReloadedEvent) {
        MODEL_FAILS.store(0, Relaxed);
        refresh_model(host);
        rig::refresh(host);maid_backpack_render::refresh(host);
        speech::refresh(host);
        fairy::refresh(host);
        gift_box::refresh(host);
        tombstone::refresh(host);
        chair::refresh(host);
        physical_gomoku::refresh(host);
        physical_picnic::refresh(host);
        maid_bed::refresh(host);
        altar::reset_display();
    }

    fn client_level_unload(&self,_:&mut dyn ClientHost,_:&mut ClientLevelUnloadEvent<'_>){fox_scroll_ui::reset_client();maid_beacon_ui::reset_client();gift_box::reset_client();rig::clear_beg_client();rig::clear_attack_client();rig::clear_ride_client();rig::clear_jump_client();maid_backpack_render::clear();}
    fn player_logged_out(&self,_:&mut dyn ServerHost,event:&mut PlayerLoggedOutEvent<'_>){fox_scroll_ui::forget_player(event.player);maid_beacon_ui::forget_player(event.player);}
    fn server_about_to_start(&self,_:&mut dyn ServerHost,_:&mut ServerAboutToStartEvent){maid_inventory::reset_pack_delay();maid_experience_death::reset();fox_scroll::reset();maid_board::clear_jobs();physical_gomoku::reset();physical_picnic::reset();maid_bed::reset();maid_beacon::reset();maid_beacon_ui::reset_server();maid_joy::reset();maid_pickup::reset();maid_snack::reset();maid_panic::reset();scarecrow::reset();melee::reset();ranged_ai::reset();range::reset();rockets::reset();tridents::reset();fishing::reset();fairy::reset();gift_box::reset();extinguishing::reset();maid_animals::reset_breath();maid_animals::reset_heal_meals();maid_follow::reset_beg();}
    fn server_stopping(&self,h:&mut dyn ServerHost,_:&mut ServerStoppingEvent){fox_scroll::flush(h);scarecrow::flush(h);maid_joy::flush(h);maid_animals::stop_all_breath(h);maid_animals::stop_all_heal_meals(h);}
    fn server_stopped(&self,_:&mut dyn ServerHost,_:&mut ServerStoppedEvent){maid_inventory::reset_pack_delay();maid_experience_death::reset();fox_scroll::reset();maid_board::clear_jobs();physical_gomoku::reset();physical_picnic::reset();maid_bed::reset();maid_beacon::reset();maid_beacon_ui::reset_server();maid_joy::reset();maid_pickup::reset();maid_snack::reset();maid_panic::reset();scarecrow::reset();melee::reset();ranged_ai::reset();range::reset();rockets::reset();tridents::reset();fishing::reset();fairy::reset();gift_box::reset();extinguishing::reset();maid_animals::reset_breath();maid_animals::reset_heal_meals();maid_follow::reset_beg();}
    fn block_changed(&self,l:&dyn LevelHost,e:&mut BlockChangedEvent){scarecrow::changed(l,e);maid_joy::changed(l,e);}
    fn server_tick(&self, host: &mut dyn ServerHost, _: &mut ServerTickEvent<'_>) {
        extinguishing::maintain();maid_inventory::tick_pack_delay();
        // 客户端写不了控制台，所以把客户端侧的烘焙轨迹和心跳借服务端 tick 打出来：
        // 玩家什么都不用点，日志里就能看到卡在哪一步、客户端 tick 还动不动。
        log::report(host);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        // 这个 wasm 平台没有时钟（std::time 会 panic: time not implemented），
        // 所以只能按“每次做多少活”分片，不能按毫秒预算分片。
        let n = TICKS.fetch_add(1, Relaxed);
        let trace = n < 40;
        if trace && n == 0 {
            // 订阅表是“引擎到底会不会叫我们”的唯一凭据：钩子没被订阅 = 永远不会被调用。
            let subs = <Self as Hooks>::subscribed(self);
            let has = subs.iter().flatten().any(|h| *h as usize == mod_api::HookId::EntityInteract as usize);
            let ticks = subs.iter().flatten().any(|h| *h as usize == mod_api::HookId::ClientTickPost as usize);
            log::crumb(host, &format!("subs={} entity_interact={} client_tick={}", subs.len(), has, ticks));
            SUBS_EI.store(has, Relaxed);
        }
        if trace { log::crumb(host, &format!("T{n} enter")); }
        let every = if MODEL_FAILS.load(Relaxed) >= 3 { 200 } else { 20 };
        if n % every == 0 && model_handle().is_none() {
            refresh_model(host);
            if trace { log::crumb(host, &format!("T{n} refresh ok={}", model_handle().is_some())); }
        }
        fox_scroll_ui::tick(host);
        maid_beacon_ui::tick(host);
        maid_screen::tick(host);
        altar::client_tick(host);
        fairy::client_tick(host);
        gift_box::client_tick(host);
        let seen=SEEN.lock().unwrap_or_else(|e|e.into_inner()).take().unwrap_or_default();
        if trace { log::crumb(host, &format!("T{n} screen seen={}", seen.len())); }
        rig::prune(&seen);
        rig::client_tick(host,&seen);maid_backpack_render::client_tick(host,&seen);
        fishing::client_tick(host,&seen);

        if trace { log::crumb(host, &format!("T{n} rig")); }
        speech::client_tick(host,&seen);
        maid_schedule::client_tick(host,&seen);
        if trace { log::crumb(host, &format!("T{n} speech")); }
        let mut states=HashSet::new();
        for id in seen {
            if let Some(e)=host.entity(id){if WAIT.get_existing(host,Holder::Entity(id)).ok().flatten()==Some(true)||maid_joy::seated(host,e){states.insert(id);}}
        }
        *CLIENT_WAIT.lock().unwrap_or_else(|e|e.into_inner())=Some(states);
        if trace { log::crumb(host, &format!("T{n} done")); }
    }

    fn gui_render_post(&self,_:&dyn ClientHost,e:&mut GuiRenderPostEvent<'_>){altar::hud(e)}
    fn render_name_tag(&self,host:&dyn ClientHost,event:&mut RenderNameTagEvent<'_>){
        speech::name_tag(host,event);
    }
    fn render_level_stage(&self,host:&dyn ClientHost,event:&mut RenderLevelStageEvent<'_>){
        speech::render_stickers(host,event);
        altar::render_display(event);
    }
    fn living_incoming_damage(&self,host:&mut dyn LevelRandomHost,event:&mut LivingIncomingDamageEvent<'_>)->Flow {
        if fairy_danmaku::incoming(host,event)==Flow::Cancel{return Flow::Cancel;}
        if event.kind!=MAID {return Flow::Continue;}
        let Ok(id)=u32::try_from(event.entity) else{return Flow::Continue;};
        // Explicit vanilla damage types. Unknown modded types remain unchanged.
        let name=match event.source.damage_type {
            "minecraft:fall"=>Some("fall_protect_bauble"),
            "minecraft:explosion"|"minecraft:player_explosion"|"minecraft:bad_respawn_point"=>Some("explosion_protect_bauble"),
            "minecraft:in_fire"|"minecraft:on_fire"|"minecraft:lava"|"minecraft:hot_floor"|"minecraft:fireball"|"minecraft:unattributed_fireball"=>Some("fire_protect_bauble"),
            "minecraft:drown"=>Some("drown_protect_bauble"),
            "minecraft:magic"|"minecraft:indirect_magic"|"minecraft:sonic_boom"=>Some("magic_protect_bauble"),
            "minecraft:arrow"|"minecraft:trident"|"minecraft:thrown"|"minecraft:mob_projectile"=>Some("projectile_protect_bauble"),
            _=>None
        };
        let projectile=matches!(event.source.damage_type,"minecraft:arrow"|"minecraft:trident"|"minecraft:thrown"|"minecraft:mob_projectile");
        if projectile && PROTECTION.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&id)).is_some_and(|set|set.contains("nimble_fabric")) {
            ACCESSORY_EVENTS.lock().unwrap_or_else(|e|e.into_inner()).get_or_insert_with(HashMap::new).entry(id).or_default().push("nimble_fabric");
            event.container.set_new_damage(0.);
            return Flow::Cancel;
        }
        if let Some(name)=name {
            if PROTECTION.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|m|m.get(&id)).is_some_and(|set|set.contains(name)) {
                ACCESSORY_EVENTS.lock().unwrap_or_else(|e|e.into_inner()).get_or_insert_with(HashMap::new).entry(id).or_default().push(name);
                event.container.set_new_damage(0.);
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }
    fn living_damage_post(&self,_:&mut dyn LevelRandomHost,event:&mut LivingDamagePostEvent<'_>){
        if event.kind==MAID && event.container.health_damage()>0. && event.container.should_cause_side_effects(){
            if let Ok(id)=u32::try_from(event.entity){speech::queue_hurt(id);self.hurt_pause.lock().unwrap_or_else(|e|e.into_inner()).insert(id,2);}
        }
    }
    fn living_death(&self,host:&mut dyn ServerHost,event:&mut LivingDeathEvent<'_>)->Flow{
        let kind=event_kind(host,event.kind,event.entity);
        if kind==fairy::FAIRY{fairy::drop_power(host,event.entity);}
        if kind==MAID {
            if let Some(e)=host.entity(event.entity) {
                if maid_inventory::revive_bauble(host,e,event.source.damage_type,self.totem_particle.get().copied(),self.heart.get().copied()){
                    return Flow::Cancel;
                }
                maid_experience_death::capture(host,e,event.source.damage_type);
                maid_inventory::favor_on_death(host,e);
                speech::death(host,e);
            }
        }
        Flow::Continue
    }

    fn living_experience_drop(&self,host:&mut dyn ServerHost,event:&mut LivingExperienceDropEvent<'_>)->Flow{maid_experience_death::native_drop(host,event);Flow::Continue}
    fn living_death_post(&self,host:&mut dyn ServerHost,event:&mut LivingDeathPostEvent<'_>){maid_experience_death::finish(host,event);}
    fn loot_table_load(&self,_:&dyn DataLoadContext,event:&mut LootTableLoadEvent<'_>){original_loot::modify(event);}
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        rockets::register(registrar);
        physical_gomoku::register(registrar);
        physical_picnic::register(registrar);
        maid_bed::register(registrar);
        maid_beacon::register(registrar);
        maid_beacon_ui::register(registrar);
        fox_scroll::register(registrar);
        fox_scroll_ui::register(registrar);
        fishing::register(registrar);extinguishing::register(registrar);
        let key=registrar.block_key(scarecrow::ID);registrar.block_part(key,scarecrow::Scarecrow);
        let cabinet=registrar.block_key(snack_cabinet::ID);registrar.block_part(cabinet,snack_cabinet::SnackCabinet);maid_snack::register(registrar);
        for id in maid_joy::IDS{let block=registrar.block_key(id);registrar.block_part(block,maid_joy::JoyBlock);}
        let _=self.trail.set(registrar.particle_key("minecraft:crit"));
        let _=self.magic.set(registrar.particle_key("minecraft:end_rod"));
        let _ = self.heart.set(registrar.particle_key("minecraft:heart"));
        let _ = self.heal_particle.set(registrar.particle_key("minecraft:entity_effect"));
        let _ = self.totem_particle.set(registrar.particle_key("minecraft:totem_of_undying"));
        let _ = self.sweep.set(registrar.particle_key("minecraft:sweep_attack"));
        maid_items::register(registrar);gift_box::register(registrar);
        for name in ["camera","servant_bell","trumpet","kappa_compass","smart_slab_init","smart_slab_empty","photo","extinguisher","wireless_io","maid_egg","film","power_point","chair"] {
            let key=registrar.item_key(&format!("touhou_little_maid:{name}"));
            registrar.item_part(key,maid_items::ItemActions{maids:self.maids.clone()});
        }
    }

    fn player_logged_in(&self,host:&mut dyn ServerHost,event:&mut PlayerLoggedInEvent<'_>){
        let holder=Holder::Player(event.player);
        let Some(player)=host.player(event.player)else{return};if player.is_fake(host)!=Some(false)||player.is_spectator(host)!=Some(false){return}
        if matches!(GUIDE_RECEIVED.get_existing(host,holder),Ok(None)|Ok(Some(false))){
         if let Some(book)=host.item_from_snbt(GUIDE_SNBT){let _=host.transaction(|h,tx|{give::give(h,tx,event.player,&book)?;GUIDE_RECEIVED.set(h,holder,true).map_err(|_|())});}
        }
        if matches!(fairy::INITIAL.get_existing(host,holder),Ok(None)|Ok(Some(false))){
         if let Some(slab)=maid_items::new_stack(host,"smart_slab_init").and_then(|s|maid_items::tagged(host,s,[("owner".into(),Tag::String(format!("{:032x}",event.player).as_str().into()))].into())){
          let _=host.transaction(|h,tx|{give::give(h,tx,event.player,&slab)?;fairy::INITIAL.set(h,holder,true).map_err(|_|())});
         }
        }
    }

    fn right_click_block(&self,side:HostSide<'_>,event:&mut RightClickBlockEvent<'_>)->Flow{
      let HostSide::Server(h)=side else{return Flow::Continue};maid_beacon::click(h,event).or_else(||maid_bed::click(h,event)).or_else(||physical_picnic::click(h,event)).or_else(||physical_gomoku::click(h,event)).or_else(||shrine::click(h,event)).or_else(||altar::click(h,event)).unwrap_or(Flow::Continue)
    }

    fn entity_join_level(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if fairy_danmaku::join(host,event)||range::join(host,event)||rockets::join(host,event)||tridents::join(host,event){return Flow::Cancel}
        let kind=event_kind(host,event.kind,event.entity.into());
        if kind==chair::KIND{if let Some(e)=host.entity(event.entity.into()){chair::join(host,e);}return Flow::Continue;}
        if kind==maid_joy::KIND{if let Some(e)=host.entity(event.entity.into()){maid_joy::join(host,e);}return Flow::Continue;}
        if kind==tombstone::KIND{if let Some(e)=host.entity(event.entity.into()){tombstone::join(host,e);fox_scroll::observe(host,e,fox_scroll::Kind::Grave,None);}return Flow::Continue;}
        if kind==gift_box::KIND{if let Some(e)=host.entity(event.entity.into()){gift_box::join(host,e);}return Flow::Continue;}
        if kind==fairy::FAIRY{if let Some(e)=host.entity(event.entity.into()){fairy::join(host,e);}return Flow::Continue;}
        let maid = kind == MAID;
        if JOIN_LOG.fetch_add(1, Relaxed) < 30 {
            let subs = <Self as Hooks>::subscribed(self);
            let has = subs.iter().flatten().any(|h| *h as usize == mod_api::HookId::EntityInteract as usize);
            log::slog(host, &format!("join kind={} maid={} subs={} ei={}", event.kind, maid, subs.len(), has));
        }
        if maid
            && let Ok(id) = u32::try_from(event.entity)
            && let Some(entity) = host.entity(id)
            && let Some(mob) = host.mob(entity)
        {
            melee::forget(entity.id());maid_animals::cancel_breath(host,entity.id());maid_animals::forget_heal_meal(host,entity.id());rig::home_food_pose(host,entity,0);maid_follow::forget_beg(entity.id());rig::beg_pose(host,entity,false);ranged_ai::join(host,entity);rig::sync_airborne(host,entity);maid_backpack_render::reload(host,entity);
            mob.set_persistence_required(host);
            let _=mob.set_can_pick_up_loot(host,false);
            // Avoid inherited villager brain, trader potion/avoid/panic/trade goals.
            for g in mob.goals(host).unwrap_or_default(){let _=mob.remove_goal(host,g.id);}
            for g in mob.target_goals(host).unwrap_or_default(){let _=mob.remove_target_goal(host,g.id);}
            // Original MaidSwimJumpTask is driven below; native Float would
            // jump unconditionally during submerged pathfinding. Keep floatable paths.
            let _=mob.set_can_float(host,true);
            let _=mob.add_goal(host,8,&GoalSpec::LookAtPlayer{range:8.,probability:0.04,only_horizontal:false,mobs:false,only:None});
            let _=mob.add_goal(host,9,&GoalSpec::RandomLookAround);
            if owner_id(host,id).is_none(){
                let _=mob.add_goal(host,7,&GoalSpec::Stroll{speed:0.35,interval:120,water_avoiding:Some(0.8),swim:false,flying:false});
            }
            mob.stop(host);
            if let Some(l)=host.living(entity){let _=l.set_attribute_base(host,"minecraft:movement_speed",0.4);}

            maid_inventory::restore_favor(host,entity);
            speech::join(host,entity);
            let wait=waiting(host,id);
            let stand=maid_inventory::standing(host,id);
            let _=(wait,stand);
            mob.set_no_ai(host, false);
            if entity.name(host).is_none() || entity.name(host).is_some_and(|n| matches!(n.as_str(),"村民"|"Villager"|"流浪商人"|"Wandering Trader"|"女仆"|"小女仆"|"Maid"|"Little Maid"|"entity.minecraft.villager"|"entity.minecraft.wandering_trader")) { let _=entity.set_custom_name(host,Some(Text::translate(MAID_NAME,vec![]))); }
            fishing::join(host,entity);
            self.maids.lock().unwrap_or_else(|e|e.into_inner()).insert(id,(entity,event.dimension.to_owned()));
        }
        Flow::Continue
    }

    fn living_conversion_pre(
        &self,
        _: &mut dyn ServerHost,
        event: &mut LivingConversionPreEvent<'_>,
    ) -> Flow {
        // The engine prototype must never turn a maid into a zombified piglin.
        if event.kind == MAID && event.outcome == "minecraft:zombified_piglin" {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn entity_leave_level(&self, host: &mut dyn ServerHost, event:&mut EntityLeaveLevelEvent<'_>) {
        fairy_danmaku::leave(event);if event.kind==gift_box::KIND{gift_box::forget(event.entity);}if event.kind==fairy::FAIRY{fairy::leave(event.entity);}range::leave(event);rockets::leave(event);tridents::leave(event);fishing::forget(host,event.entity);
        if event.kind==MAID {
            melee::forget(event.entity);maid_animals::cancel_breath(host,event.entity);maid_animals::forget_heal_meal(host,event.entity);ranged_ai::leave(host,event.entity);
            if let Some(m)=PROTECTION.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){m.remove(&event.entity);}
            if let Some(m)=ACCESSORY_EVENTS.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){m.remove(&event.entity);}
            speech::leave(event.entity);
            maid_pickup::forget(event.entity);maid_snack::forget(event.entity);maid_panic::forget(event.entity);maid_schedule::forget(event.entity);maid_follow::forget(event.entity);maid_follow::forget_ride(event.entity);maid_follow::forget_beg(event.entity);
            self.hurt_pause.lock().unwrap_or_else(|e|e.into_inner()).remove(&event.entity);
            self.work_targets.lock().unwrap_or_else(|e|e.into_inner()).remove(&event.entity);
            self.animal_targets.lock().unwrap_or_else(|e|e.into_inner()).remove(&event.entity);
            self.maids.lock().unwrap_or_else(|e|e.into_inner()).remove(&event.entity);
            let close:Vec<_>=self.menus.lock().unwrap_or_else(|e|e.into_inner()).iter().filter(|(_,s)|s.entity.id()==event.entity).map(|(u,s)|(*u,*s)).collect();
            for (u,s) in close { if host.menu(u,s.window).is_some(){host.close_menu(u);} self.menus.lock().unwrap_or_else(|e|e.into_inner()).remove(&u); }
        }
    }
    fn level_tick_pre(&self, side:HostSide<'_>, event:&mut LevelTickPreEvent){
        if let HostSide::Server(host)=side{fairy_danmaku::maintain(host,event.level,false);}
    }
    fn level_tick_post(&self, side:HostSide<'_>, event:&mut LevelTickPostEvent) {
        let HostSide::Server(host)=side else{return;};
        maid_experience_death::prune(host,event.level);
        fairy_danmaku::maintain(host,event.level,true);
        range::prune(host,event.level);rockets::tick(host,event.level);tridents::tick(host,event.level);extinguishing::tick(host,event.level);
        if ranged_ai::has_active()||fishing::has_active()||melee::has_active()||maid_animals::breath_any()||maid_animals::heal_meal_any(){
            let mut blocked:HashSet<u32>=self.menus.lock().unwrap_or_else(|e|e.into_inner()).values().map(|s|s.entity.id()).collect();
            blocked.extend(maid_panic::active_ids());
            blocked.extend(self.hurt_pause.lock().unwrap_or_else(|e|e.into_inner()).iter().filter(|(_,n)|**n>0).map(|(&id,_)|id));
            // Native charge clock runs at actual one-tick granularity. Only
            // existing ranged sessions, never a full-level scan here.
            maid_animals::breath_tick(host,event.level,&blocked);
            maid_animals::heal_meal_tick(host,event.level,&blocked,self.heal_particle.get().copied(),self.heart.get().copied());
            melee::tick(host,event.level,&blocked);
            ranged_ai::tick(host,event.level,&blocked,self.trail.get().copied());
            fishing::tick(host,event.level,&blocked);
        }
        let Some(now)=event.level.game_time(host)else{return;};
        let Some(dim)=event.level.dimension().id(host) else{return;};
        let entities:Vec<_>=self.maids.lock().unwrap_or_else(|e|e.into_inner()).values().filter(|(_,d)|*d==dim).map(|(entity,_)|*entity).collect();
        for &entity in &entities{rig::sync_airborne(host,entity);if now%10==0{maid_backpack_render::visibility(host,entity);}}
        fox_scroll::tick(host,event.level,&entities,now);
        maid_recovery::tick(host,event.level,&entities,self.heal_particle.get().copied());
        gift_box::tick_level(host,event.level);
        if now%10!=0{maid_swim::tick(host,event.level,&entities);return;}
        scarecrow::tick(host,event.level);
        physical_picnic::maintain(host,event.level);
        maid_bed::maintain(host,event.level);
        maid_beacon::maintain(host,event.level);
        maid_joy::tick_level(host,event.level,now);
        fairy::tick(host,event.level);
        altar::collect_orbs(host,event.level);
        altar::sync_display(host,event.level);
        let active:HashMap<_,_>=self.menus.lock().unwrap_or_else(|e|e.into_inner()).iter().filter(|(_,s)|entities.contains(&s.entity)).map(|(u,s)|(*u,*s)).collect();
        // Rotate a bounded number of active game menus instead of allowing
        // many maids' cooperative searches to accumulate in the same update.
        let mut boards:Vec<_>=active.iter().filter(|(_,m)|m.view==0&&maid_inventory::work_mode(host,m.entity.id())==21).map(|(u,_)|*u).collect();
        boards.sort_unstable();
        let count=boards.len();
        if count!=0{boards.rotate_left((now.div_euclid(10).rem_euclid(count as i64)) as usize);}
        boards.truncate(2);
        for (uuid,session) in &active {
            if !valid_menu(host,*uuid,*session) {
                if host.menu(*uuid,session.window).is_some(){host.close_menu(*uuid);}
                self.menus.lock().unwrap_or_else(|e|e.into_inner()).remove(uuid);
                continue;
            }
            // Resume a durable AI turn only for a currently authorized owner.
            if boards.contains(uuid) && maid_board::tick(host,session.entity,*uuid){
                let items=maid_inventory::items(host,session.entity,*uuid,session.page,session.bag_page,session.selected,session.view);
                let _=host.menu_set_items(*uuid,session.window,items);
                continue;
            }
            // 好感度在界面外变化时（进食/下棋/死亡），每 100 tick 把数值同步回槽位。
            if event.level.game_time(host).unwrap_or(0)%100==0 {
                let current=maid_inventory::favor(host,session.entity.id());
                let shown=host.menu(*uuid,session.window)
                    .and_then(|m|m.slot(host,maid_inventory::STATUS))
                    .flatten()
                    .and_then(|s|maid_inventory::status_data(host,&s,"favor"));
                if shown!=Some(current) {
                    let items=maid_inventory::items(host,session.entity,*uuid,session.page,session.bag_page,session.selected,session.view);
                    let _=host.menu_set_items(*uuid,session.window,items);
                }
            }
        }
        for entity in entities.iter().copied() {
            if host.entity(entity.id())!=Some(entity) { maid_follow::forget_beg(entity.id());maid_joy::forget(entity.id());maid_pickup::forget(entity.id());maid_snack::forget(entity.id());melee::forget(entity.id());maid_animals::forget_heal_meal(host,entity.id());self.maids.lock().unwrap_or_else(|e|e.into_inner()).remove(&entity.id());continue; }
            if host.living(entity).and_then(|l|l.alive(host))!=Some(true){maid_follow::cancel_beg(host,entity);continue;}
            if maid_oven::tick(host,event.level,entity.id(),10){
                for (uuid,session) in &active{
                    if session.entity==entity&&session.view==2&&valid_menu(host,*uuid,*session){
                        let items=maid_inventory::items(host,entity,*uuid,session.page,session.bag_page,session.selected,session.view);
                        let _=host.menu_set_items(*uuid,session.window,items);
                    }
                }
            }
            maid_tank::tick(host,event.level,entity);
            maid_inventory::favor_tick(host,entity);
            maid_inventory::sync_armor(host,entity);
            // Native timed work/self-heal meals share exclusive hand and pack control.
            if owner_id(host,entity.id()).is_some() {
                let time=event.level.game_time(host).unwrap_or(0);
                if time%60==0 && !maid_animals::breath_active(entity.id()) && !maid_animals::heal_meal_active(entity.id()) && !active.values().any(|m|m.entity==entity){maid_inventory::magnet_pickup(host,entity);}
                if time%100==0 && !maid_animals::breath_active(entity.id()) && !maid_animals::heal_meal_active(entity.id()) && !active.values().any(|m|m.entity==entity){maid_inventory::wireless_tick(host,entity,event.level);}
                // Work meals use a real timed hand/pack session below. No
                // unconditional food deletion or guaranteed favor gain here.
            }
            let pending=ACCESSORY_EVENTS.lock().unwrap_or_else(|e|e.into_inner()).as_mut().and_then(|m|m.remove(&entity.id())).unwrap_or_default();
            for name in pending {
                let maximum=match name {"fall_protect_bauble"|"explosion_protect_bauble"=>32,"fire_protect_bauble"|"magic_protect_bauble"=>128,_=>64};
                let _=maid_inventory::wear_bauble(host,entity.id(),&format!("touhou_little_maid:{name}"),maximum);
                if name=="nimble_fabric" {
                    if let (Some(l),Some(pos))=(host.living(entity),entity.position(host)) {
                        for attempt in 0..16 {
                            let seed=(event.level.game_time(host).unwrap_or(0) as u64).wrapping_add((entity.id() as u64)*31).wrapping_add(attempt*7919);
                            let dx=((seed.wrapping_mul(1103515245)>>12)%17) as f64-8.;
                            let dz=((seed.wrapping_mul(1664525).wrapping_add(1013904223)>>13)%17) as f64-8.;
                            if l.random_teleport(host,[pos[0]+dx,pos[1]+((attempt%5) as f64-2.),pos[2]+dz],None){break;}
                        }
                    }
                }
            }
            let mut effects=HashSet::new();
            for name in ["nimble_fabric","fall_protect_bauble","explosion_protect_bauble","fire_protect_bauble","drown_protect_bauble","magic_protect_bauble","projectile_protect_bauble"] {
                if maid_inventory::has_bauble(host,entity.id(),&format!("touhou_little_maid:{name}")) {effects.insert(name);}
            }
            PROTECTION.lock().unwrap_or_else(|e|e.into_inner()).get_or_insert_with(HashMap::new).insert(entity.id(),effects);
            speech::tick(host,entity);
            // A content entity inherits the template's display label. Do not touch player-given names.
            if let Some(n)=entity.name(host) {
                if matches!(n.as_str(),"村民"|"Villager"|"minecraft:villager"|"entity.minecraft.villager") || n.starts_with("entity.minecraft.villager.") {
                    let _=entity.set_custom_name(host,Some(Text::translate(MAID_NAME,vec![])));
                }
            }
            let Some(mob)=host.mob(entity) else{maid_follow::cancel_beg(host,entity);continue;};
            let wait=waiting(host,entity.id());let fish=maid_inventory::work_mode(host,entity.id())==22;
            let phase=maid_schedule::current(host,event.level,entity.id());
            if phase!=maid_schedule::Phase::Leisure{maid_joy::stop(host,entity);}
            let fishing_active=fish&&phase==maid_schedule::Phase::Work&&!maid_inventory::standing(host,entity.id());
            fishing::dismount_if_inactive(host,entity,fishing_active);
            chair::manage_maid(host,entity,wait,fish&&phase==maid_schedule::Phase::Work);
            let stationary=wait || maid_inventory::standing(host,entity.id());
            let hurt_hold={
                let mut h=self.hurt_pause.lock().unwrap_or_else(|e|e.into_inner());
                if let Some(n)=h.get_mut(&entity.id()){let hold=*n>0;*n=n.saturating_sub(1);if !hold{h.remove(&entity.id());}hold}else{false}
            };
            // Keep physics enabled during hurt and while waiting. Navigation can
            // stop without suspending gravity or knockback simulation.
            if stationary||hurt_hold{maid_joy::stop(host,entity);maid_pickup::forget(entity.id());maid_panic::forget(entity.id());maid_follow::cancel_beg(host,entity);maid_follow::forget(entity.id());melee::cancel(entity.id());ranged_ai::cancel(host,entity);maid_schedule::wake(host,entity);mob.stop(host);if mob.no_ai(host)==Some(true){mob.set_no_ai(host,false);}continue;}
            if mob.no_ai(host)==Some(true){mob.set_no_ai(host,false);}
            let Some(owner)=owner_id(host,entity.id()) else{maid_panic::stop(host,entity);maid_follow::stop_beg(host,entity);ranged_ai::cancel(host,entity);continue;};
            if active.values().any(|m|m.entity==entity) {maid_joy::stop(host,entity);maid_pickup::forget(entity.id());maid_panic::forget(entity.id());maid_follow::cancel_beg(host,entity);maid_follow::forget(entity.id());melee::cancel(entity.id());ranged_ai::cancel(host,entity);maid_schedule::wake(host,entity);mob.stop(host); continue; }
            if maid_animals::breath_active(entity.id())||maid_animals::start_breath(host,event.level,entity,owner){
                maid_joy::stop(host,entity);
                maid_panic::forget(entity.id());maid_follow::cancel_beg(host,entity);melee::cancel(entity.id());ranged_ai::cancel(host,entity);maid_follow::forget(entity.id());mob.stop(host);let _=mob.set_target(host,None);continue;
            }
            let mut work=maid_inventory::work_mode(host,entity.id());
            let have=maid_inventory::favor_level(maid_inventory::favor(host,entity.id()));
            if have<maid_work::required_level(work){
                let _=maid_inventory::WORK.set(host,Holder::Entity(entity.id()),0);work=0;
            }
            // Original panic sensor is creeper-only, before normal work/follow.
            // Explicit combat and firefighting orders never panic.
            let panic_restriction=maid_inventory::home(host,entity).or_else(||if phase==maid_schedule::Phase::Leisure{maid_schedule::leisure_center(host,event.level,entity)}else{maid_schedule::work_center(host,event.level,entity)});
            let attack_order=maid_inventory::attacking(host,entity.id());
            if maid_panic::tick(host,event.level,entity,work,attack_order,panic_restriction){
                maid_joy::interrupt(host,entity);
                melee::cancel(entity.id());ranged_ai::cancel(host,entity);fishing::leave(host,entity.id());
                self.work_targets.lock().unwrap_or_else(|e|e.into_inner()).remove(&entity.id());
                self.animal_targets.lock().unwrap_or_else(|e|e.into_inner()).remove(&entity.id());
                continue;
            }
            if !maid_animals::home_meal_active(entity.id())&&(maid_animals::heal_meal_active(entity.id())||maid_animals::start_heal_meal(host,event.level,entity,owner)){
                maid_joy::stop(host,entity);
                maid_follow::cancel_beg(host,entity);melee::cancel(entity.id());ranged_ai::cancel(host,entity);
                fishing::leave(host,entity.id());mob.stop(host);let _=mob.set_target(host,None);continue;
            }
            // Explicit battle orders take precedence over a sleeping/leisure shift
            // when a hostile target is around; resume the shift after combat.
            let ranged=(4..=7).contains(&work);
            if ranged||(!maid_inventory::attacking(host,entity.id())&&work!=23){melee::cancel(entity.id());}
            if matches!(work,4|5|7){
                if range::ready(host,entity,work)&&ranged_ai::engage(host,event.level,entity,owner,work){maid_joy::interrupt(host,entity);maid_follow::cancel_beg(host,entity);maid_schedule::wake(host,entity);continue;}
                ranged_ai::cancel(host,entity);
            }else{
                ranged_ai::cancel(host,entity);
                if (if ranged{range::ready(host,entity,work)}else{work==23||maid_inventory::attacking(host,entity.id())}) &&
                    combat_task(host,event.level,entity,owner,work,if work==6{self.magic.get().copied()}else{self.trail.get().copied()},self.sweep.get().copied()){maid_joy::interrupt(host,entity);maid_follow::cancel_beg(host,entity);maid_schedule::wake(host,entity);continue;}
            }
            if phase==maid_schedule::Phase::Work&&maid_animals::start_work_meal(host,event.level,entity,owner){
                maid_follow::cancel_beg(host,entity);melee::cancel(entity.id());ranged_ai::cancel(host,entity);
                fishing::leave(host,entity.id());mob.stop(host);let _=mob.set_target(host,None);continue;
            }
            // Leisure is the source IDLE activity. Preserve rest and explicit
            // work orders; the basic follow mode may beg when no core task wins.
            if phase==maid_schedule::Phase::Leisure{
                let restriction=maid_inventory::home(host,entity);let anchor=maid_schedule::leisure_center(host,event.level,entity);
                if maid_follow::beg_tick(host,event.level,entity,owner,restriction,anchor){maid_joy::interrupt(host,entity);continue;}
                if maid_joy::tick(host,event.level,entity,phase,restriction.or(anchor)){
                    let _=maid_animals::start_home_meal(host,event.level,entity,owner);
                    continue;
                }
                if maid_snack::tick(host,event.level,entity,owner,phase,restriction.or(anchor)){
                    maid_follow::cancel_beg(host,entity);continue;
                }
                if maid_pickup::tick(host,event.level,entity,phase,restriction.or(anchor)){continue;}
            }else if phase==maid_schedule::Phase::Rest||work!=0{maid_follow::stop_beg(host,entity);}
            if phase==maid_schedule::Phase::Rest{maid_pickup::forget(entity.id());maid_snack::interrupt(entity.id());}
            if maid_schedule::tick(host,event.level,entity){maid_follow::cancel_beg(host,entity);maid_follow::forget(entity.id());continue;}
            let home=maid_inventory::home(host,entity).or_else(||maid_schedule::work_center(host,event.level,entity));
            if let Some(center)=home{if entity.position(host).is_some_and(|p|!maid_inventory::home_allows(home,p)){maid_follow::cancel_beg(host,entity);mob.move_to(host,center,0.6);continue;}}

            // Follow-owner is a core behavior, ahead of acquisition of a new work target.
            // An existing explicit home (even in another dimension) must not follow.
            let follow_allowed=home.is_none()
                && maid_inventory::HOME.get_existing(host,Holder::Entity(entity.id())).is_ok_and(|v|v.is_none_or(|d|d.is_empty()))
                && maid_items::SCHEDULE.get_existing(host,Holder::Entity(entity.id())).is_ok_and(|v|v.is_none_or(|d|d.is_empty()));
            if follow_allowed && (maid_follow::vehicle_tick(host,event.level,entity,owner)||maid_follow::tick(host,event.level,entity,owner)){
                maid_follow::cancel_beg(host,entity);
                self.work_targets.lock().unwrap_or_else(|e|e.into_inner()).remove(&entity.id());
                self.animal_targets.lock().unwrap_or_else(|e|e.into_inner()).remove(&entity.id());
                continue;
            }
            if !follow_allowed{maid_follow::forget(entity.id());maid_follow::forget_ride(entity.id());}
            if work==0&&maid_follow::beg_tick(host,event.level,entity,owner,home,None){continue;}
            if work==22 {fishing::prepare(host,event.level,entity,owner,home);continue;}
            if work==20 && extinguishing::rescue(host,event.level,entity,owner,home){continue;}
            if work==16 && maid_animals::feed_owner(host,event.level,entity,owner,home){continue;}
            // Source snack task requires an available movement goal. Existing
            // animal/block work is not abandoned; combat, meals, owner follow,
            // fishing and fire rescue have already had their priority.
            let busy=self.work_targets.lock().unwrap_or_else(|e|e.into_inner()).contains_key(&entity.id())
                ||self.animal_targets.lock().unwrap_or_else(|e|e.into_inner()).contains_key(&entity.id());
            if !busy && phase==maid_schedule::Phase::Work && maid_snack::tick(host,event.level,entity,owner,phase,home){
                maid_follow::cancel_beg(host,entity);continue;
            }
            // 新增工作模式：烹饪（烤 + 合成）与酿造药水。
            if work==24 {maid_cook::tick(host,event.level,entity.id(),10);}
            if work==25 {maid_brew::tick(host,event.level,entity.id(),10);}
            if matches!(work,11|17|19) && maid_animals::ready(host,entity,work) {
                let mut targets=self.animal_targets.lock().unwrap_or_else(|e|e.into_inner());
                let mut target=targets.get(&entity.id()).copied().filter(|e|host.entity(e.id())==Some(*e)&&e.level(host)==entity.level(host)&&maid_animals::eligible(host,event.level,entity,*e,work,home));
                let time=event.level.game_time(host).unwrap_or(0);
                if target.is_none() && (time/10+entity.id() as i64).rem_euclid(4)==0 {
                    target=maid_animals::find(host,event.level,entity,work,home);
                }
                if let Some(t)=target {
                    targets.insert(entity.id(),t);
                    if let (Some(at),Some(to))=(entity.position(host),t.position(host)) {
                        let d=(at[0]-to[0]).powi(2)+(at[1]-to[1]).powi(2)+(at[2]-to[2]).powi(2);
                        if d<4. && event.level.line_of_sight(host,[at[0],at[1]+1.3,at[2]],[to[0],to[1]+1.,to[2]])==Some(true) {
                            mob.stop(host);
                            if time%(if work==17{40}else{20})==0 {if maid_animals::act(host,event.level,entity,t,work,home){rig::attack(host,entity);}targets.remove(&entity.id());}
                        } else {mob.move_to(host,to,0.5);}
                    }
                    continue;
                }
                targets.remove(&entity.id());
            }
            if maid_work::block_mode(work) && maid_work::ready(host,entity,work) {
                let mut targets=self.work_targets.lock().unwrap_or_else(|e|e.into_inner());
                let mut target=targets.get(&entity.id()).copied().filter(|p|maid_work::valid(host,event.level,entity,*p,work,home));
                let time=event.level.game_time(host).unwrap_or(0);
                if target.is_none() && (time/10+entity.id() as i64).rem_euclid(4)==0 {
                    if let Some(at)=entity.position(host){target=maid_work::find(host,event.level,entity,at,work,home);}
                }
                if let Some(p)=target {
                    targets.insert(entity.id(),p);
                    let to=[p[0] as f64+0.5,p[1] as f64+0.5,p[2] as f64+0.5];
                    if let Some(at)=entity.position(host) {
                        let d=(at[0]-to[0]).powi(2)+(at[1]+0.8-to[1]).powi(2)+(at[2]-to[2]).powi(2);
                        let reach=match work{9=>2.25,12|18=>4.0,_=>6.25};
                        if d<=reach && maid_work::reachable(host,event.level,[at[0],at[1]+1.3,at[2]],p) {
                            mob.stop(host);
                            if time%20==0 {if maid_work::harvest(host,event.level,entity,p,work,home){rig::attack(host,entity);}targets.remove(&entity.id());}
                        } else {
                            mob.move_to(host,to,0.5);
                        }
                    }
                    continue;
                }
                targets.remove(&entity.id());
                // 身边没活干就在工作区里走动巡逻，否则只会站在作物够不到的地方发呆。
                if (time/40+entity.id() as i64).rem_euclid(2)==0 {
                    if let Some(at)=entity.position(host) {
                        let seed=(time as u64/40).wrapping_mul(6364136223846793005).wrapping_add(entity.id() as u64*1442695040888963407);
                        let dx=((seed>>13)%9) as i32-4;
                        let dz=((seed>>23)%9) as i32-4;
                        let base=[at[0].floor() as i32,at[1].floor() as i32,at[2].floor() as i32];
                        let mut spot=None;
                        for dy in [0i32,-1,-2,1,2] {
                            let p=[base[0]+dx,base[1]+dy,base[2]+dz];
                            let floor_ok=event.level.block_face_sturdy(host,[p[0],p[1]-1,p[2]],BlockFace::Up,SupportType::Full)==Some(true);
                            let free=event.level.block(host,p).is_some_and(|b|b.id(host)=="minecraft:air");
                            if floor_ok&&free {spot=Some([p[0] as f64+0.5,p[1] as f64,p[2] as f64]);break}
                        }
                        if let Some(s)=spot.filter(|p|maid_inventory::home_allows(home,*p)){mob.move_to(host,s,0.45);}
                    }
                }
            }
            if maid_pickup::tick(host,event.level,entity,phase,home){continue;}
            if maid_items::SCHEDULE.get_existing(host,Holder::Entity(entity.id())).ok().flatten().is_some_and(|d|maid_items::str_tag(&d,"dimension")==event.level.dimension().id(host)){mob.stop(host);continue;}
            if home.is_some(){if !maid_work::block_mode(work){mob.stop(host);}continue;}
            // No competing tail movement: the core owner-follow controller already
            // owns chase/teleport, and idle/work navigation can keep its own target.

        }
        // Evaluate after ten-tick work navigation has made its decision. On
        // other ticks the same native jump request runs just once per maid.
        maid_swim::tick(host,event.level,&entities);
    }
    fn menu_clicked(&self,host:&mut dyn ServerHost,event:&mut MenuClickedEvent) {
        let session=self.menus.lock().unwrap_or_else(|e|e.into_inner()).get(&event.uuid).copied();
        let Some(mut session)=session.filter(|s|s.window==event.window)else{return;};
        if !valid_menu(host,event.uuid,session) { host.close_menu(event.uuid);return; }
        maid_animals::cancel_breath(host,session.entity.id());maid_animals::cancel_heal_meal(host,session.entity.id());ranged_ai::cancel(host,session.entity);
        let id=session.entity.id();
        if let Ok(index)=usize::try_from(event.slot) {
          // A stale skin-picker session returns to the regular inventory.
          if session.view==4{session.view=0;session.selected=None;}
          if matches!(session.view,1..=3)&&maid_inventory::device(host,id)!=session.view{
            session.view=0;session.selected=None;
            self.menus.lock().unwrap_or_else(|e|e.into_inner()).insert(event.uuid,session);
            let items=maid_inventory::items(host,session.entity,event.uuid,session.page,session.bag_page,session.selected,session.view);
            let _=host.menu_set_items(event.uuid,event.window,items);return;
          }
          // New device-bag wire is separate from ordinary pickup and board cells.
          // A delayed device packet must never become a main-page inventory click.
          if event.mode==2&&maid_inventory::device_bag_slots().contains(&index){
            if let Some(right)=maid_inventory::device_bag_wire(session.view,event.mode as i32,index,event.button as i32){
              if host.menu(event.uuid,event.window).is_some(){
                session.selected=maid_inventory::select_or_move(host,event.uuid,session.entity,session.page,session.bag_page,session.selected,index,session.view,right);
              }
            }
            self.menus.lock().unwrap_or_else(|e|e.into_inner()).insert(event.uuid,session);
            let items=maid_inventory::items(host,session.entity,event.uuid,session.page,session.bag_page,session.selected,session.view);
            let _=host.menu_set_items(event.uuid,event.window,items);return;
          }
          // 设备页（工作台/熔炉/水箱）：整页自己处理，处理完刷新槽位并返回。
          // Reserved wire Slot/SWAP for config. Every other mode on this
          // settings view is a no-op: delayed config packets cannot move items
          // or trigger home/ride/pickup controls in a different page.
          if session.view==maid_subconfig::VIEW || (event.mode==2&&index==maid_subconfig::COMMAND_SLOT){
            match maid_subconfig::wire(session.view,event.mode as i32,index,event.button as i32){
              Some(maid_subconfig::Wire::Open)=>{session.view=maid_subconfig::VIEW;session.selected=None;}
              Some(maid_subconfig::Wire::Close)=>{session.view=0;session.selected=None;}
              Some(maid_subconfig::Wire::Change(change))=>{let _=maid_subconfig::apply(host,session.entity,change);}
              None=>{}
            }
            self.menus.lock().unwrap_or_else(|e|e.into_inner()).insert(event.uuid,session);
            let items=maid_inventory::items(host,session.entity,event.uuid,session.page,session.bag_page,session.selected,session.view);
            let _=host.menu_set_items(event.uuid,event.window,items);return;
          }
          if session.view!=0 {
            match (event.mode,index) {
              (0,maid_inventory::BACKPACK) if event.button==0=>{
                refund_menu_craft_grid(host,event.uuid,session);session.view=0;session.selected=None;
              },
              (0,maid_inventory::FOLLOW) if session.view==1=>{
                if !maid_craft::clear(host,id){if let Some(p)=host.player(event.uuid){let _=p.action_bar(host,ui("craft_no_room"));}}
                session.selected=None;
              }
              (0,9) if session.view==1=>{
                match session.entity.level(host).map(|level|maid_craft::take(host,level,id)) {
                  Some(Ok(_))=>{if let Some(player)=host.player(event.uuid){let _=player.action_bar(host,ui("craft_done"));}}
                  Some(Err(()))=>{if let Some(player)=host.player(event.uuid){let _=player.action_bar(host,ui("craft_no_room"));}}
                  None=>{}
                }
                session.selected=None;
              }
              (0,i) if (0..=1).contains(&event.button)&&((i<9&&(session.view==1||i<3))||(54..90).contains(&i))=>{
                if host.menu(event.uuid,event.window).is_some(){
                  session.selected=maid_inventory::select_or_move(host,event.uuid,session.entity,session.page,session.bag_page,session.selected,i,session.view,event.button==1);
                }
              }
              _=>{}
            }
            self.menus.lock().unwrap_or_else(|e|e.into_inner()).insert(event.uuid,session);
            let items=maid_inventory::items(host,session.entity,event.uuid,session.page,session.bag_page,session.selected,session.view);
            let _=host.menu_set_items(event.uuid,event.window,items);
            return;
          }
          let current_work=maid_inventory::work_mode(host,id);
          if event.mode==2&&index==maid_inventory::STAND_SLOT&&(5..=6).contains(&event.button){
            let n=maid_schedule::cycle(host,session.entity,event.button==6);
            if let Some(p)=host.player(event.uuid){let _=p.action_bar(host,Text::literal(format!("日程：{}",maid_schedule::name(n))));}
            let items=maid_inventory::items(host,session.entity,event.uuid,session.page,session.bag_page,session.selected,session.view);let _=host.menu_set_items(event.uuid,event.window,items);return;
          }
          if event.mode==2&&index==maid_inventory::STAND_SLOT&&event.button==4 {
            if let Some(mode)=maid_inventory::cycle_pickup(host,id){
              if let Some(p)=host.player(event.uuid){let _=p.action_bar(host,Text::literal(match mode{maid_experience_plan::PickType::Items=>"拾取：仅物品",maid_experience_plan::PickType::Experience=>"拾取：仅经验",maid_experience_plan::PickType::All=>"拾取：全部"}));}
            }
            maid_pickup::forget(id);
            let items=maid_inventory::items(host,session.entity,event.uuid,session.page,session.bag_page,session.selected,session.view);let _=host.menu_set_items(event.uuid,event.window,items);return;
          }
          if event.mode==2&&index==maid_inventory::STAND_SLOT&&event.button==3 {
            if let Some(enabled)=maid_inventory::toggle_rideable(host,id){
              if !enabled{maid_follow::forget_ride(id);}
              if let Some(p)=host.player(event.uuid){let _=p.action_bar(host,Text::literal(if enabled{"跟随乘坐已开启"}else{"跟随乘坐已关闭"}));}
            }
            let items=maid_inventory::items(host,session.entity,event.uuid,session.page,session.bag_page,session.selected,session.view);let _=host.menu_set_items(event.uuid,event.window,items);return;
          }
          if event.mode==2&&index==maid_inventory::STAND_SLOT&&event.button==2 {
            session.bag_page^=1;session.selected=None;
            self.menus.lock().unwrap_or_else(|e|e.into_inner()).insert(event.uuid,session);
            let items=maid_inventory::items(host,session.entity,event.uuid,session.page,session.bag_page,session.selected,session.view);
            let _=host.menu_set_items(event.uuid,event.window,items);return;
          }
          if event.mode==2&&index==maid_inventory::STAND_SLOT&&(0..=1).contains(&event.button){
             if event.button==0 {let enabled=maid_inventory::toggle_home(host,session.entity);if let Some(p)=host.player(event.uuid){let _=p.action_bar(host,Text::literal(if enabled{"家园模式已开启"}else{"已切换为跟随模式"}));}}
             else {let enabled=!maid_inventory::pickup(host,id);let _=maid_inventory::PICKUP.set(host,Holder::Entity(id),enabled);if let Some(p)=host.player(event.uuid){let _=p.action_bar(host,Text::literal(if enabled{"拾取掉落物已开启"}else{"拾取掉落物已关闭"}));}}
             self.work_targets.lock().unwrap_or_else(|e|e.into_inner()).remove(&id);self.animal_targets.lock().unwrap_or_else(|e|e.into_inner()).remove(&id);
             let items=maid_inventory::items(host,session.entity,event.uuid,session.page,session.bag_page,session.selected,session.view);let _=host.menu_set_items(event.uuid,event.window,items);return;
          }

          // 潜行左键点背包槽：有专用界面的背包打开对应设备页。
          if event.mode==2 && event.button==0 && index==maid_inventory::BACKPACK {
            let view=maid_inventory::device(host,id);
            if view>0 {
              session.view=view;session.selected=None;
              self.menus.lock().unwrap_or_else(|e|e.into_inner()).insert(event.uuid,session);
              let items=maid_inventory::items(host,session.entity,event.uuid,session.page,session.bag_page,session.selected,session.view);
              let _=host.menu_set_items(event.uuid,event.window,items);
              return;
            }
          } else if current_work==21 && event.mode==2 && maid_board::cell_from_wire(index,event.button as i32).is_some() {
            if let Some(cell)=maid_board::cell_from_wire(index,event.button as i32){let _=maid_board::play(host,id,cell,self.heart.get().copied());}
          } else if current_work==21 && event.mode==2 && index==maid_inventory::VOICE && event.button==7 {
            let _=maid_board::reset(host,id);
          } else if current_work==21 && event.mode==2 && index==maid_inventory::VOICE && event.button==8 {
            let _=maid_inventory::WORK.set(host,Holder::Entity(id),0);
          } else {
          let work_index=if event.mode==2 && event.button>=0 && event.button<9 {
            if index==maid_inventory::STATUS {Some(event.button as usize)}
            else if index==maid_inventory::VOICE {Some(9+event.button as usize)}else{None}
          }else{None};
          if let Some(mode)=work_index.and_then(|n|maid_work::MODES.get(n)).copied() {
            // 好感度等级不足时不切换工作模式（与饰品栏同一套等级门槛）。
            let need=maid_work::required_level(mode);
            let have=maid_inventory::favor_level(maid_inventory::favor(host,id));
            if have<need {
              if let Some(player)=host.player(event.uuid){
                let _=player.action_bar(host,Text::translate("gui.touhou_little_maid.bauble_button.need_favorability_level",vec![Text::literal(need.to_string())]));
              }
              return;
            }
            let _=maid_inventory::WORK.set(host,Holder::Entity(id),mode as i32);
            let _=maid_inventory::ATTACK.set(host,Holder::Entity(id),false);
            let _=WAIT.set(host,Holder::Entity(id),false);
            let _=maid_inventory::STAND.set(host,Holder::Entity(id),false);
            // 原版切任务时自动把背包里的所需工具换到主手。
            if let Some(e)=host.entity(id) && mode>=3 {let _=maid_work::equip_for(host,e,mode);}
            self.work_targets.lock().unwrap_or_else(|e|e.into_inner()).remove(&id);
            self.animal_targets.lock().unwrap_or_else(|e|e.into_inner()).remove(&id);
            fishing::leave(host,id);
            if let Some(m)=host.mob(session.entity){m.stop(host);m.set_no_ai(host,false);}
            session.selected=None;
          } else if event.mode==2 && index==maid_inventory::FOLLOW && (3..=7).contains(&event.button) {
            let mode=event.button as usize;
            let need=maid_work::required_level(mode);
            let have=maid_inventory::favor_level(maid_inventory::favor(host,id));
            if have<need {
              if let Some(player)=host.player(event.uuid){
                let _=player.action_bar(host,Text::translate("gui.touhou_little_maid.bauble_button.need_favorability_level",vec![Text::literal(need.to_string())]));
              }
              session.selected=None;
              return;
            }
            if host.transaction(|h,_|{
              let holder=Holder::Entity(id);
              maid_inventory::WORK.set(h,holder,if mode==3{0}else{mode as i32}).map_err(|_|())?;
              maid_inventory::ATTACK.set(h,holder,mode==3).map_err(|_|())?;
              WAIT.set(h,holder,false).map_err(|_|())?;
              maid_inventory::STAND.set(h,holder,false).map_err(|_|())
            }).is_ok(){
              if let Some(m)=host.mob(session.entity){m.stop(host);m.set_no_ai(host,false);}
              // 原版切战斗任务会自动配武器：攻击模式从背包挑剑/斧，远程挑弓弩等。
              if mode>=3 {
               let _=maid_work::equip_for(host,session.entity,mode);
               if !range::ready(host,session.entity,mode) && mode>3 {
                if let Some(player)=host.player(event.uuid){let _=player.action_bar(host,ui(&format!("need_{mode}")));}
               }
              }
            }
            session.selected=None;
          } else if event.mode==1 {
            if let Some(menu)=host.menu(event.uuid,event.window){
              let _=maid_inventory::quick_move(host,event.uuid,menu,session.entity,session.page,session.bag_page,index);
            }
            session.selected=None;
          } else if event.mode==0 && (0..=1).contains(&event.button) {
            match index {
              maid_inventory::FOLLOW|maid_inventory::STAND_SLOT|maid_inventory::SIT=>{
                let sit=index==maid_inventory::SIT;let stand=index==maid_inventory::STAND_SLOT;
                if host.transaction(|h,_|{
                    maid_inventory::WORK.set(h,Holder::Entity(id),0).map_err(|_|())?;
                    WAIT.set(h,Holder::Entity(id),sit).map_err(|_|())?;
                    maid_inventory::STAND.set(h,Holder::Entity(id),stand).map_err(|_|())?;
                    maid_inventory::ATTACK.set(h,Holder::Entity(id),false).map_err(|_|())
                }).is_ok(){
                    if let Some(m)=host.mob(session.entity){m.stop(host);m.set_target(host,None);m.set_no_ai(host,false);}
                    if let Some(player)=host.player(event.uuid){let _=player.action_bar(host,ui(if sit{"wait_feedback"}else if stand{"stand_feedback"}else{"follow_feedback"}));}
                }
                session.selected=None;
              },
              maid_inventory::VOICE=>{speech::preview(host,session.entity);},
              maid_inventory::STATUS=>{
                session.page=if event.button==1{(session.page+4)%5}else{(session.page+1)%5};
                session.selected=None;
              },
              _=>{if host.menu(event.uuid,event.window).is_some(){
                session.selected=maid_inventory::select_or_move(host,event.uuid,session.entity,session.page,session.bag_page,session.selected,index,session.view,event.button==1);
              }}
            }
          }
          }
        }
        self.menus.lock().unwrap_or_else(|e|e.into_inner()).insert(event.uuid,session);
        let items=maid_inventory::items(host,session.entity,event.uuid,session.page,session.bag_page,session.selected,session.view);
        let _=host.menu_set_items(event.uuid,event.window,items);
    }
    fn hears_projectile_impacts(&self,_:&dyn Host,e:&mut HearsProjectileImpactsEvent){if range::hears()||rockets::hears()||tridents::hears()||ranged_ai::has_active(){e.hears=true;}}
    fn projectile_impact(&self,h:&mut dyn ServerHost,e:&mut ProjectileImpactEvent<'_>)->Flow{if tridents::impact(e)==Flow::Cancel||rockets::impact(h,e)==Flow::Cancel{Flow::Cancel}else{range::impact(h,e)}}
    fn living_drops(&self,host:&mut dyn ServerHost,event:&mut LivingDropsEvent<'_>)->Flow{
        let kind=event_kind(host,event.kind,event.entity);
        if kind==MAID{tombstone::capture(host,event.entity,event.drops);}
        if kind==tombstone::KIND{tombstone::fallback_drops(host,event.entity,event.drops);}
        if kind==chair::KIND{chair::drop_if_killed(host,event.entity,event.drops);}
        Flow::Continue
    }
    fn item_tooltip(&self,host:&dyn ClientHost,event:&mut ItemTooltipEvent<'_>){
        maid_items::tooltip(host,event.stack,event.lines);
        fox_scroll_ui::tooltip(host,event.stack,event.lines);
        maid_bed::tooltip(host,event.stack,event.lines);
        maid_beacon::tooltip(host,event.stack,event.lines);
        maid_tank::tooltip(host,event.stack,event.lines);
        if event.stack.item().id(host)==scarecrow::ID{event.lines.push((Text::literal("阻止周围48格内生成女仆妖精（97×97方形范围）"),0xffaaaaaa));}
        if event.stack.item().id(host).ends_with(":film"){maid_film::tooltip(host,event.stack,event.lines);}
        let id=event.stack.item().id(host);
        if id.starts_with("touhou_little_maid:")&&!matches!(id.as_str(),"touhou_little_maid:maid_beacon"|"touhou_little_maid:maid_bed"|"touhou_little_maid:red_fox_scroll"|"touhou_little_maid:white_fox_scroll"|"touhou_little_maid:wireless_io"|"touhou_little_maid:scarecrow"|"touhou_little_maid:servant_bell"|"touhou_little_maid:trumpet"|"touhou_little_maid:camera"|"touhou_little_maid:photo"|"touhou_little_maid:smart_slab_init"|"touhou_little_maid:smart_slab_empty"|"touhou_little_maid:kappa_compass"|"touhou_little_maid:entity_id_copy"|"touhou_little_maid:extinguisher"|"touhou_little_maid:maid_egg"|"touhou_little_maid:maid_backpack_small"|"touhou_little_maid:maid_backpack_middle"|"touhou_little_maid:maid_backpack_big"|"touhou_little_maid:mute_bauble"|"touhou_little_maid:substitute_jizo"|"touhou_little_maid:ultramarine_orb_elixir"|"touhou_little_maid:nimble_fabric"|"touhou_little_maid:item_magnet_bauble"|"touhou_little_maid:fall_protect_bauble"|"touhou_little_maid:explosion_protect_bauble"|"touhou_little_maid:fire_protect_bauble"|"touhou_little_maid:magic_protect_bauble"|"touhou_little_maid:projectile_protect_bauble"|"touhou_little_maid:drown_protect_bauble"|"touhou_little_maid:favorability_tool_add"|"touhou_little_maid:favorability_tool_reduce"|"touhou_little_maid:favorability_tool_full"){
            event.lines.push((ui("item_pending"),0xffa0a0a0));
        }
    }
    fn screen_render_pre(&self,host:&dyn ClientHost,event:&mut ScreenRenderPreEvent<'_>)->Flow{
        if maid_beacon_ui::active(host)||fox_scroll_ui::active(host)||maid_screen::valid(host,event.screen).is_some(){Flow::Cancel}else{Flow::Continue}
    }
    fn screen_render_post(&self,host:&dyn ClientHost,event:&mut ScreenRenderPostEvent<'_>){if maid_beacon_ui::active(host){maid_beacon_ui::draw(host,event);}else if fox_scroll_ui::active(host){fox_scroll_ui::draw(host,event);}else{maid_screen::render(host,event);}}
    fn screen_mouse_button_pressed_pre(&self,host:&dyn ClientHost,event:&mut ScreenMouseButtonPressedPreEvent<'_>)->Flow{if maid_beacon_ui::active(host){maid_beacon_ui::press(host,event)}else if fox_scroll_ui::active(host){fox_scroll_ui::press(host,event)}else{maid_screen::press(host,event)}}
    fn screen_mouse_button_released_pre(&self,host:&dyn ClientHost,event:&mut ScreenMouseButtonReleasedPreEvent<'_>)->Flow{
        if maid_beacon_ui::active(host)||fox_scroll_ui::active(host){Flow::Cancel}else{maid_screen::release(host,event)}
    }
    fn screen_mouse_scrolled_pre(&self,host:&dyn ClientHost,event:&mut ScreenMouseScrolledPreEvent<'_>)->Flow{if maid_beacon_ui::active(host)||fox_scroll_ui::active(host){Flow::Cancel}else{maid_screen::scroll(host,event)}}
    fn screen_closing(&self,h:&dyn ClientHost,_:&mut ScreenClosingEvent<'_>){if fox_scroll_ui::active(h){fox_scroll_ui::reset_client();}if maid_beacon_ui::active(h){maid_beacon_ui::reset_client();}maid_screen::clear();}
    fn menu_closed(&self,host:&mut dyn ServerHost,event:&mut MenuClosedEvent) {
        // The native menu may already be closed. Match the exact recorded
        // window, release the lock, then act only on the same live UUID.
        let session=take_closed_maid_menu(&self.menus,event.uuid,event.window);
        if let Some(session)=session{refund_menu_craft_grid(host,event.uuid,session);}
    }
    fn entity_interact(&self, mut side: HostSide<'_>,event:&mut EntityInteractEvent<'_>)->Option<InteractionResult>{
        let id=u32::try_from(event.entity).unwrap_or(u32::MAX);
        let kind=match &side{HostSide::Server(h)=>event_kind(*h,event.kind,id),HostSide::Client(h)=>event_kind(*h,event.kind,id)};
        if kind==maid_joy::KIND{return Some(InteractionResult::Consume);}
        if kind==chair::KIND{
            if let HostSide::Server(h)=side {if let (Some(e),Some(p))=(u32::try_from(event.entity).ok().and_then(|id|h.entity(id)),h.players().acting_player()){chair::interact(h,e,p,event.hand);return Some(InteractionResult::SuccessServer);}}
            return Some(InteractionResult::Consume);
        }
        if kind==tombstone::KIND{
            if let HostSide::Server(h)=side {if let (Some(e),Some(p))=(u32::try_from(event.entity).ok().and_then(|id|h.entity(id)),h.players().acting_player()){tombstone::interact(h,e,p,event.hand);return Some(InteractionResult::SuccessServer);}}
            return Some(InteractionResult::Consume);
        }
        if kind==gift_box::KIND{
            if let HostSide::Server(h)=side {if let (Some(e),Some(p))=(u32::try_from(event.entity).ok().and_then(|id|h.entity(id)),h.players().acting_player()){gift_box::interact(h,e,p,event.hand);return Some(InteractionResult::SuccessServer);}}
            return Some(InteractionResult::Consume);
        }
        let maid = kind == MAID;
        if let HostSide::Server(ref mut h)=side {
            let typ = u32::try_from(event.entity).ok().and_then(|id|h.entity(id)).and_then(|e|e.kind(*h)).map(|k|k.id(*h)).unwrap_or_default();
            log::crumb(*h,&format!("interact kind={} real={} maid={} hand={:?}", event.kind, typ, maid, event.hand));
            log::slog(*h,&format!("interact kind={} real={} maid={} hand={:?}", event.kind, typ, maid, event.hand));
            // 客户端没法写控制台：顺手把它记的皮肤状态打出来，玩家右键一下女仆就能拿到。
            if let Some(line)=log::take_diag(){log::slog(*h,&line);}
            log::slog(*h,&log::stats());
            
        }
        if !maid{
            let HostSide::Server(host)=side else{return None};
            if let (Some(p),Some(e))=(host.players().acting_player(),u32::try_from(event.entity).ok().and_then(|id|host.entity(id))){
                if p.is_spectator(host)==Some(false) && maid_items::inspect_id(host,e,p,event.hand){return Some(InteractionResult::SuccessServer)}
            }
            return None
        }
        let HostSide::Server(host)=side else{return Some(InteractionResult::Consume);};
        let Some(player)=host.players().acting_player()else{return Some(InteractionResult::Consume);};
        if player.is_fake(host)!=Some(false)||player.is_spectator(host)!=Some(false){return Some(InteractionResult::Consume);}
        let Ok(id)=u32::try_from(event.entity)else{return Some(InteractionResult::Consume);};
        let Some(entity)=host.entity(id)else{return Some(InteractionResult::Consume);};
        if host.living(entity).and_then(|l|l.alive(host))!=Some(true){return Some(InteractionResult::Consume);}
        if maid_items::inspect_id(host,entity,player,event.hand){return Some(InteractionResult::SuccessServer)}
        match owner_id(host,id) {
            None=>{
                if try_tame(host,event.entity,event.hand,self.heart.get().copied()){
                    speech::tamed(host,entity);
                    let _=player.action_bar(host,ui("tamed"));
                    return Some(InteractionResult::SuccessServer);
                }
                let _=player.action_bar(host,ui("unowned"));
            }
            Some(owner) if owner==player.uuid() && event.hand==Hand::Main=>{
                maid_animals::cancel_breath(host,entity.id());maid_animals::cancel_heal_meal(host,entity.id());ranged_ai::cancel(host,entity);
                if maid_items::interact(host,entity,player,event.hand){return Some(InteractionResult::SuccessServer);}
                if maid_inventory::favor_tool(host,entity,player,event.hand){return Some(InteractionResult::SuccessServer);}
                if maid_inventory::apply_jizo(host,entity,player,event.hand){return Some(InteractionResult::SuccessServer);}
                if maid_inventory::feed_held(host,entity,player,event.hand){return Some(InteractionResult::SuccessServer);}
                if maid_inventory::equip_pack(host,entity,player,event.hand){return Some(InteractionResult::SuccessServer);}
                if maid_inventory::equip_held(host,entity,player,event.hand){return Some(InteractionResult::SuccessServer);}
                if player.entity().is_shift_key_down(host)==Some(true) {
                    if maid_inventory::deposit_held(host,entity,player,event.hand){return Some(InteractionResult::SuccessServer);}
                    toggle_wait(host,entity,player);
                }else{
                    if let Some(mob)=host.mob(entity){mob.stop(host);}
                    let items=maid_inventory::items(host,entity,player.uuid(),0,0,None,0);
                    let title=Text::translate("nclr.touhou_little_maid.management",vec![Text::literal(id.to_string())]);
                    let entity_uuid=entity.uuid(host).filter(|&u|u!=0);
                    if let Ok(Some(window))=host.open_menu(player.uuid(),maid_inventory::ROWS,title,items,MenuReplace::CloseFirst){
                        self.menus.lock().unwrap_or_else(|e|e.into_inner()).insert(owner,MaidMenu{window,entity,entity_uuid,page:0,bag_page:0,selected:None,view:0});
                    } else { let _=player.action_bar(host,ui("menu_unavailable")); }
                }
                return Some(InteractionResult::SuccessServer);
            }
            Some(owner) if owner!=player.uuid()=>{
                // 原版 NTR 物品：持有 owner_conversion_tool 可以抢走别人的女仆。
                if try_convert(host,event.entity,event.hand){
                    speech::tamed(host,entity);
                    let _=player.action_bar(host,ui("tamed"));
                    return Some(InteractionResult::SuccessServer);
                }
                let _=player.action_bar(host,ui("not_owner"));
            }
            _=>{}
        }
        Some(InteractionResult::Consume)
    }

}

// Attack only known hostile mobs. Never target players, other maids or livestock.
fn hostile(kind:&str)->bool {
 matches!(kind,fairy::FAIRY|"minecraft:evoker"|"minecraft:vex"|"minecraft:warden"|"minecraft:wither"|"minecraft:elder_guardian"|"minecraft:zoglin"|"minecraft:piglin_brute"|"minecraft:zombie"|"minecraft:skeleton"|"minecraft:creeper"|"minecraft:spider"|"minecraft:cave_spider"|"minecraft:husk"|"minecraft:stray"|"minecraft:drowned"|"minecraft:slime"|"minecraft:witch"|"minecraft:phantom"|"minecraft:pillager"|"minecraft:vindicator"|"minecraft:ravager"|"minecraft:enderman"|"minecraft:zombie_villager"|"minecraft:blaze"|"minecraft:ghast"|"minecraft:magma_cube"|"minecraft:wither_skeleton"|"minecraft:silverfish"|"minecraft:shulker"|"minecraft:guardian"|"minecraft:bogged"|"minecraft:breeze")
}
fn combat_visible(h:&dyn ServerHost,level:LevelRef,a:EntityRef,b:EntityRef)->bool{
 let (Some(a),Some(b))=(a.eye_position(h),b.eye_position(h))else{return false};
 level.line_of_sight(h,a,b)==Some(true)||level.clip(h,a,b,ClipBlock::Collider,ClipFluid::None).is_some_and(|v|v.miss)
}
fn combat_task(host:&mut dyn ServerHost,level:LevelRef,maid:EntityRef,owner:u128,work:usize,fx:Option<ParticleKey>,sweep_fx:Option<ParticleKey>)->bool {
 let guard=work==23;let ranged=(4..=7).contains(&work);let mut shots=Vec::new();
 let Some(pos)=maid.position(host)else{return false};
 let owner_pos=if guard {
  let Some(player)=host.player(owner)else{return false};
  if player.level(host)!=maid.level(host){return false}
  let Some(p)=player.entity().position(host)else{return false};
  if (pos[0]-p[0]).powi(2)+(pos[1]-p[1]).powi(2)+(pos[2]-p[2]).powi(2)>144.{return false}
  Some(p)
 }else{None};
 let Some(near)=level.entities_in(host,pos.map(|v|v-12.),pos.map(|v|v+12.))else{return false};
 let mut best:Option<(EntityRef,[f64;3],f64)>=None;
 for e in near {
  if e==maid || host.player(owner).is_some_and(|p|p.entity()==e){continue}
  let Some(kind)=e.kind(host)else{continue};
  // 原版按 Enemy 接口判定（MobCategory.MONSTER），这样原版和模组的敌对生物都能打，
  // 不再依赖一张手写白名单。
  let enemy=kind.category(host)==Some(MobCategory::Monster)||host.entity_type_is_enemy(&kind.id(host));
  if !enemy && !hostile(&kind.id(host)){continue}
  let Some(l)=host.living(e)else{continue};if l.alive(host)!=Some(true){continue}
  let Some(at)=e.position(host)else{continue};
  // Guard mode keeps engagement close to the owner rather than roaming.
  if let Some(p)=owner_pos {
   if (at[0]-p[0]).powi(2)+(at[1]-p[1]).powi(2)+(at[2]-p[2]).powi(2)>64.{continue}
  }
  let d=(at[0]-pos[0]).powi(2)+(at[1]-pos[1]).powi(2)+(at[2]-pos[2]).powi(2);
  // 近战不会追天上的目标（恶魂/幻翼），否则会一直原地往天上跑。
  if !ranged && (at[1]-pos[1]).abs()>4. {continue}
  if d>144. || !ranged && best.is_some_and(|(_,_,b)|b<=d){continue}
  if ranged && !combat_visible(host,level,maid,e){continue}
  if ranged{shots.push((e,at,d));}else{best=Some((e,at,d));}
 }
 if ranged{
  if shots.is_empty(){return false}
  shots.sort_by(|a,b|a.2.total_cmp(&b.2));
  if let Some(m)=host.mob(maid){m.stop(host);}
  let to=shots[0].1;
  let yaw=(pos[0]-to[0]).atan2(to[2]-pos[2]).to_degrees();
  let _=maid.set_rotation(host,yaw as f32,0.);
  range::fire(host,level,maid,work,pos,&shots,fx);
  return true
 }
 let Some((target,at,d))=best else{melee::cancel(maid.id());if let Some(m)=host.mob(maid){let _=m.set_target(host,None);}return false};
 // 原版 getMeleeAttackRangeSqr：实体触达 + 好感度加成（0/1/3/5 格）
 let reach=3.0+maid_inventory::favor_reach_of(host,maid);
 let reach_sqr=reach*reach;
 let visible=combat_visible(host,level,maid,target);
 if let Some(m)=host.mob(maid){
  let living_target=host.living(target);let _=m.look_at(host,at);let _=m.set_target(host,living_target);
  if d>reach_sqr||!visible{m.move_to(host,at,0.65);}else{m.stop(host);}
 }
 melee::engage(host,level,maid,target,owner,work,sweep_fx);
 true
}

/// 主手剑类的横扫之刃附魔比例（原版 EnchantmentHelper.getSweepingDamageRatio）。
/// 1.20.5 起附魔 id 从 `minecraft:sweeping_edge` 改名成 `minecraft:sweeping`，两个都认。
fn sweeping_ratio(host:&mut dyn ServerHost,maid:EntityRef)->Option<f32> {
 let main=host.living(maid)?.equipment(host,EquipmentSlot::MainHand)?;
 if !main.item().id(host).ends_with("_sword"){return None}
 let level=main.enchantments().into_iter()
  .find(|(name,_)|name=="minecraft:sweeping"||name=="minecraft:sweeping_edge")
  .map(|(_,n)|n)?;
 if level==0{return None}
 Some(level as f32/(level as f32+1.))
}

fn take_closed_maid_menu(menus:&Mutex<HashMap<u128,MaidMenu>>,uuid:u128,window:i32)->Option<MaidMenu>{
    let mut menus=menus.lock().unwrap_or_else(|e|e.into_inner());
    if menus.get(&uuid).is_some_and(|s|s.window==window){menus.remove(&uuid)}else{None}
}
fn refund_menu_craft_grid(host:&mut dyn ServerHost,uuid:u128,session:MaidMenu){
    // Only the owner of the exact living maid from this view may receive
    // the stored grid. Stale close, replaced entity, death, disconnected
    // player or an unsupported native inventory leaves all items in BAG.
    if session.view!=1{return}
    let Some(expected)=session.entity_uuid else{return};
    let Some(e)=host.entity(session.entity.id()).filter(|&v|v==session.entity)else{return};
    if e.uuid(host)!=Some(expected)||host.living(e).and_then(|l|l.alive(host))!=Some(true)||owner_id(host,e.id())!=Some(uuid){return}
    let Some(p)=host.player(uuid)else{return};
    if p.entity().level(host).is_none_or(|l|e.level(host)!=Some(l))||host.living(p.entity()).and_then(|l|l.alive(host))!=Some(true){return}
    if maid_inventory::refund_craft_grid(host,uuid,e.id())!=Some(true){
        let _=p.action_bar(host,Text::literal("合成材料未完全退回，剩余物品仍保存在女仆合成格"));
    }
}
fn valid_menu(host:&mut dyn ServerHost,uuid:u128,session:MaidMenu)->bool {
    host.menu(uuid,session.window).is_some() &&
    host.entity(session.entity.id())==Some(session.entity) &&
    session.entity_uuid.is_none_or(|expected|session.entity.uuid(host)==Some(expected)) &&
    host.living(session.entity).and_then(|l|l.alive(host))==Some(true) &&
    owner_id(host,session.entity.id())==Some(uuid) &&
    host.player(uuid).and_then(|p|p.within_entity_reach(host,session.entity,EntityReach::Container))==Some(true)
}

fn try_tame(host: &mut dyn ServerHost, id: i32, hand: Hand, heart: Option<ParticleKey>) -> bool {
    let Some(player) = host.players().acting_player() else {
        return false;
    };
    if player.is_fake(host) != Some(false) {
        return false;
    }
    let Ok(id) = u32::try_from(id) else {
        return false;
    };
    let Some(entity) = host.entity(id) else {
        return false;
    };
    if host.living(entity).and_then(|living| living.alive(host)) != Some(true) {
        return false;
    }
    let holder = Holder::Entity(id);
    if !matches!(OWNER.get_existing(host, holder), Ok(None)) {
        return false;
    }

    let Some((place, cake)) = taming_stack(host, player.uuid(), hand) else {
        return false;
    };
    let creative = player.has_infinite_materials(host) == Some(true);
    let owner = format!("{:032x}", player.uuid());
    let committed = host.transaction(|host, transaction| {
        if !creative && place.extract(host, transaction, &cake, 1) != 1 {
            return Err(());
        }
        OWNER.set(host, holder, owner).map_err(|_| ())?;
        maid_schedule::SHIFT.set(host,holder,0).map_err(|_|())
    });
    if committed.is_err() {
        return false;
    }
    fox_scroll::observe(host,entity,fox_scroll::Kind::Maid,None);

    if let Some(mob) = host.mob(entity) {
        mob.stop(host);
        let _=mob.remove_goal(host,"stroll");
        mob.set_target(host, None);
    }
    if let Some((heart, level, [x, y, z])) = heart
        .zip(entity.level(host))
        .zip(entity.position(host))
        .map(|((heart, level), at)| (heart, level, at))
    {
        level.send_particles(
            host, &ParticleOptions::simple(heart), None,
            [x, y + 1.5, z], [0.3, 0.25, 0.3], 0.02, 7,
        );
    }
    true
}

/// 原版 NTR 物品：把别人的女仆改成自己的主人（非创造模式消耗 1 个）。
fn try_convert(host: &mut dyn ServerHost, id: i32, hand: Hand) -> bool {
    let Some(player) = host.players().acting_player() else {
        return false;
    };
    if player.is_fake(host) != Some(false) {
        return false;
    }
    let Ok(id) = u32::try_from(id) else {
        return false;
    };
    let Some(entity) = host.entity(id) else {
        return false;
    };
    if host.living(entity).and_then(|living| living.alive(host)) != Some(true) {
        return false;
    }
    let hands: &[Hand] = if hand == Hand::Main {
        &[Hand::Main, Hand::Off]
    } else {
        &[Hand::Off]
    };
    let mut found = None;
    for &h in hands {
        let place = ItemPlace::PlayerHand { player: player.uuid(), hand: h };
        if let Some(stack) = place.stack(host)
            && stack.item().id(host) == "touhou_little_maid:owner_conversion_tool"
        {
            found = Some((place, ItemResource::of(&stack)));
            break;
        }
    }
    let Some((place, stack)) = found else {
        return false;
    };
    let creative = player.has_infinite_materials(host) == Some(true);
    let owner = format!("{:032x}", player.uuid());
    let committed = host.transaction(|host, transaction| {
        if !creative && place.extract(host, transaction, &stack, 1) != 1 {
            return Err(());
        }
        OWNER.set(host, Holder::Entity(id), owner).map_err(|_| ())?;
        maid_schedule::SHIFT.set(host,Holder::Entity(id),0).map_err(|_|())
    });
    if committed.is_err() {
        return false;
    }
    fox_scroll::observe(host,entity,fox_scroll::Kind::Maid,None);
    if let Some(mob) = host.mob(entity) {
        mob.stop(host);
        mob.set_target(host, None);
    }
    true
}

fn taming_stack(
    host: &mut dyn ServerHost,
    player: u128,
    hand: Hand,
) -> Option<(ItemPlace, ItemResource)> {
    // On both-handed use, vanilla tries main before off hand. A consuming
    // answer prevents prediction from dispatching a second packet.
    let hands: &[Hand] = if hand == Hand::Main {
        &[Hand::Main, Hand::Off]
    } else {
        &[Hand::Off]
    };
    for &hand in hands {
        let place = ItemPlace::PlayerHand { player, hand };
        if let Some(stack) = place.stack(host)
            && is_taming_item(host, &stack)
        {
            return Some((place, ItemResource::of(&stack)));
        }
    }
    None
}

fn is_taming_item(host: &dyn Host, stack: &ItemStack) -> bool {
    // 原版 owner_conversion_tool 也能直接驯服无主女仆（isNtr 分支）。
    if stack.item().id(host) == "touhou_little_maid:owner_conversion_tool" {
        return true;
    }
    // The NCLR iOS host does not provide the tags host area. Calling it traps
    // the entire WASM group. Match the bundled explicit entries without it.
    matches!(stack.item().id(host).as_str(),
        "minecraft:cake" |
        "kawaiidishes:cheese_cake" |
        "kawaiidishes:honey_cheese_cake" |
        "kawaiidishes:chocolate_cheese_cake" |
        "kawaiidishes:piece_of_cake" |
        "kawaiidishes:piece_of_cheesecake" |
        "kawaiidishes:piece_of_chocolate_cheesecake" |
        "kawaiidishes:piece_of_honey_cheesecake")
}

#[cfg(test)]
mod craft_close_session_tests{
 use super::*;
 use mod_api::prelude::EntitiesHost;
 #[test]fn close_matches_exact_owner_window_and_consumes_session_once(){
  let mut h=mod_api::testing::FakeHost::new();
  h.level.entity(20,"minecraft:wandering_trader");
  h.level.entity(21,"minecraft:wandering_trader");
  let maid=h.entity(20).unwrap();let other=h.entity(21).unwrap();
  let session=MaidMenu{window:8,entity:maid,entity_uuid:Some(100),page:0,bag_page:0,selected:None,view:1};
  let next=MaidMenu{window:9,entity:other,entity_uuid:Some(101),view:1,..session};
  let menus=Mutex::new(HashMap::from([(1,session),(2,next)]));
  assert!(take_closed_maid_menu(&menus,1,7).is_none());
  assert!(take_closed_maid_menu(&menus,3,8).is_none());
  assert_eq!(menus.lock().unwrap().len(),2);
  let closed=take_closed_maid_menu(&menus,1,8).unwrap();
  assert_eq!(closed.entity_uuid,Some(100));assert_eq!(closed.view,1);
  assert!(take_closed_maid_menu(&menus,1,8).is_none());
  assert!(take_closed_maid_menu(&menus,2,8).is_none());
  assert_eq!(take_closed_maid_menu(&menus,2,9).unwrap().entity_uuid,Some(101));
  assert!(menus.lock().unwrap().is_empty());
 }
}
