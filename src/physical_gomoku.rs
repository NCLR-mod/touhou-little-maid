//! Physical original 3x3 Gomoku board: actual block entities, server turns,
//! exact 15x15 source lattice, original models, and native seat ownership.
use super::{maid_board as game, maid_items as items};
use mod_api::*;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};
pub const ID: &str = "touhou_little_maid:gomoku";
const PART: &str = "touhou_little_maid:gomoku_part";
const N: usize = 15;
const MODELS: [&str; 3] = [
    "touhou_little_maid:block/gomoku",
    "touhou_little_maid:block/gomoku_black",
    "touhou_little_maid:block/gomoku_white",
];
static MESH: Mutex<Option<[ModelRef; 3]>> = Mutex::new(None);
pub fn models() -> Vec<String> {
    MODELS.map(str::to_owned).to_vec()
}
pub fn refresh(h: &dyn ClientHost) {
    let handles: Vec<_> = MODELS
        .iter()
        .filter_map(|s| {
            Identifier::parse_namespaced(s).and_then(|id| h.render_assets().model(&id).ok())
        })
        .collect();
    *MESH.lock().unwrap_or_else(|e| e.into_inner()) = handles.try_into().ok();
}
const SLOTS: [(&str, [i32; 2]); 8] = [
    ("nw", [-1, -1]),
    ("n", [0, -1]),
    ("ne", [1, -1]),
    ("w", [-1, 0]),
    ("e", [1, 0]),
    ("sw", [-1, 1]),
    ("s", [0, 1]),
    ("se", [1, 1]),
];
fn offset(p: [i32; 3], d: [i32; 2]) -> [i32; 3] {
    [p[0].saturating_add(d[0]), p[1], p[2].saturating_add(d[1])]
}
fn face(y: f32) -> &'static str {
    match ((y.rem_euclid(360.) / 90. + 0.5).floor() as i32).rem_euclid(4) {
        0 => "north",
        1 => "east",
        2 => "south",
        _ => "west",
    }
}
fn facing(s: BlockState, h: &dyn Host) -> Option<&'static str> {
    match s.property(&h.block_states(), "facing").ok().flatten()? {
        "north" => Some("north"),
        "east" => Some("east"),
        "south" => Some("south"),
        "west" => Some("west"),
        _ => None,
    }
}
fn axis_for(f: &str) -> &'static str {
    if matches!(f, "east" | "west") {
        "x"
    } else {
        "z"
    }
}
fn part_offset(s: BlockState, h: &dyn Host) -> Option<[i32; 2]> {
    let states = h.block_states();
    let p = s.property(&states, "part").ok().flatten()?;
    let (base, axis) = p.split_once('_')?;
    let f = facing(s, h)?;
    if axis != axis_for(f) {
        return None;
    }
    SLOTS.iter().find(|(n, _)| *n == base).map(|(_, o)| *o)
}
fn source(h: &dyn Host, l: LevelRef, p: [i32; 3]) -> Option<([i32; 3], &'static str)> {
    if !l.is_loaded(h, p) {
        return None;
    }
    let s = l.block_state(h, p)?;
    let f = facing(s, h)?;
    match s.block().id(h).as_str() {
        ID => Some((p, f)),
        PART => {
            let [x, z] = part_offset(s, h)?;
            Some((offset(p, [-x, -z]), f))
        }
        _ => None,
    }
}
fn loaded(h: &dyn Host, l: LevelRef, c: [i32; 3]) -> bool {
    l.is_loaded(h, c) && SLOTS.iter().all(|(_, d)| l.is_loaded(h, offset(c, *d)))
}
pub fn intact(h: &dyn Host, l: LevelRef, c: [i32; 3]) -> bool {
    if !loaded(h, l, c) {
        return false;
    }
    let Some(s) = l.block_state(h, c) else {
        return false;
    };
    if s.block().id(h) != ID {
        return false;
    }
    let Some(f) = facing(s, h) else { return false };
    SLOTS
        .iter()
        .all(|(_, d)| source(h, l, offset(c, *d)) == Some((c, f)))
}
fn space(h: &dyn Host, l: LevelRef, p: [i32; 3]) -> bool {
    l.is_loaded(h, p)
        && l.block(h, p).is_some_and(|b| {
            matches!(
                b.id(h).as_str(),
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            )
        })
        && l.block_face_sturdy(
            h,
            [p[0], p[1].saturating_sub(1), p[2]],
            BlockFace::Up,
            SupportType::Full,
        ) == Some(true)
}
fn say(h: &mut dyn ServerHost, p: PlayerRef, message: &str) {
    let _ = p.action_bar(h, Text::literal(message));
}
fn flags() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
}
pub struct BoardItem;
#[mod_api::horizon_part]
impl ItemPart for BoardItem {
    fn use_on(&self, side: HostSide<'_>, e: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(h) = side else {
            return Some(InteractionResult::Consume);
        };
        let p = h.player(e.player)?;
        let l = p.level(h)?;
        if e.hand != Hand::Main
            || p.is_fake(h) != Some(false)
            || p.is_spectator(h) != Some(false)
            || e.face != [0, 1, 0]
        {
            return Some(InteractionResult::Fail);
        }
        // Restrict manual world writes to ordinary survival/creative placement;
        // do not bypass adventure-mode placement predicates.
        if !matches!(
            p.game_mode(h),
            Some(GameMode::Survival | GameMode::Creative)
        ) {
            return Some(InteractionResult::Fail);
        }
        let c = [e.pos[0], e.pos[1].saturating_add(1), e.pos[2]];
        if !loaded(h, l, c)
            || !space(h, l, c)
            || !SLOTS.iter().all(|(_, o)| space(h, l, offset(c, *o)))
        {
            say(
                h,
                p,
                "\u{9700}\u{8981} 3\u{00d7}3 \u{7684}\u{7a7a}\u{5730}\u{3002}",
            );
            return Some(InteractionResult::Fail);
        }
        let rot = p.entity().rotation(h)?[0];
        let f = face(rot);
        let center = h.block_state_id(&format!("{ID}[facing={f}]"))?;
        let sides: Vec<_> = SLOTS
            .iter()
            .filter_map(|(n, o)| {
                h.block_state_id(&format!("{PART}[facing={f},part={n}_{}]", axis_for(f)))
                    .map(|s| (offset(c, *o), s))
            })
            .collect();
        if sides.len() != 8 {
            return Some(InteractionResult::Fail);
        }
        let creative = p.has_infinite_materials(h) == Some(true);
        let place = ItemPlace::Strict(Box::new(ItemPlace::PlayerHand {
            player: p.uuid(),
            hand: Hand::Main,
        }));
        let mut applied = Vec::with_capacity(9);
        let ok = h
            .transaction(|h, tx| {
                if !creative && place.extract(h, tx, &ItemResource::of(e.stack), 1) != 1 {
                    return Err(());
                }
                for (q, s) in sides.iter().copied().chain([(c, center)]) {
                    if !space(h, l, q) {
                        return Err(());
                    }
                    let old = l.block_state(h, q).ok_or(())?;
                    if l.set_block(h, q, s, flags()) != Ok(true) {
                        return Err(());
                    }
                    applied.push((q, old, s));
                }
                if !intact(h, l, c) || h.block_entity(l, c).is_none() {
                    return Err(());
                }
                Ok::<(), ()>(())
            })
            .is_ok();
        if !ok {
            // Current SDK documents only specific holder writes as transactional.
            // Compensate any real block placement still present after rollback.
            for (q, old, made) in applied.into_iter().rev() {
                if l.block_state(h, q) == Some(made) {
                    let _ = l.set_block(h, q, old, flags());
                }
            }
        } else {
            let _ = p
                .entity()
                .play_sound(h, "minecraft:block.wood.place", 1., 0.85);
        }
        Some(if ok {
            InteractionResult::SuccessServer
        } else {
            InteractionResult::Fail
        })
    }
}
// Physical board independent of old per-maid menu save. Its owner/maid UUID
// binds an in-progress game, while rank is kept on the actual maid.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Round {
    cells: String,
    pending: bool,
    latest: Option<usize>,
    owner: u128,
    maid: u128,
}
impl Default for Round {
    fn default() -> Self {
        Self {
            cells: ".".repeat(N * N),
            pending: false,
            latest: None,
            owner: 0,
            maid: 0,
        }
    }
}
fn encode(s: &Round) -> Compound {
    [
        ("gomoku_cells".into(), Tag::String(s.cells.as_str().into())),
        ("gomoku_pending".into(), Tag::Int(s.pending as i32)),
        (
            "gomoku_latest".into(),
            Tag::Int(s.latest.map_or(-1, |i| i as i32)),
        ),
        (
            "gomoku_owner".into(),
            Tag::String(format!("{:032x}", s.owner).as_str().into()),
        ),
        (
            "gomoku_maid".into(),
            Tag::String(format!("{:032x}", s.maid).as_str().into()),
        ),
    ]
    .into()
}
fn decode(d: &Compound) -> Option<Round> {
    let Some(cells) = items::str_tag(d, "gomoku_cells") else {
        return Some(Round::default());
    };
    if cells.len() != 225 || !cells.bytes().all(|c| matches!(c, b'.' | b'X' | b'O')) {
        return None;
    }
    let owner = u128::from_str_radix(&items::str_tag(d, "gomoku_owner")?, 16).ok()?;
    let maid = u128::from_str_radix(&items::str_tag(d, "gomoku_maid")?, 16).ok()?;
    let latest = usize::try_from(items::int_tag(d, "gomoku_latest")?)
        .ok()
        .filter(|&i| i < 225 && cells.as_bytes()[i] != b'.');
    let pending = items::int_tag(d, "gomoku_pending")? == 1;
    if pending
        && (!latest.is_some_and(|i| cells.as_bytes()[i] == b'X')
            || game::physical_finished(cells.as_bytes()))
    {
        return None;
    }
    let x = cells.bytes().filter(|&b| b == b'X').count();
    let o = cells.bytes().filter(|&b| b == b'O').count();
    if x < o
        || x > o + 1
        || ((x + o) > 0 && (owner == 0 || maid == 0 || latest.is_none()))
        || pending != (x == o + 1 && !game::physical_finished(cells.as_bytes()))
    {
        return None;
    }
    Some(Round {
        cells,
        pending,
        latest,
        owner,
        maid,
    })
}
fn put(s: &mut Round, i: usize, marker: u8) -> bool {
    if i >= 225
        || !matches!(marker, b'X' | b'O')
        || s.cells.len() != 225
        || game::physical_finished(s.cells.as_bytes())
        || s.cells.as_bytes()[i] != b'.'
        || s.pending != (marker == b'O')
    {
        return false;
    }
    let mut b = s.cells.as_bytes().to_vec();
    b[i] = marker;
    s.latest = Some(i);
    s.pending = marker == b'X' && !game::physical_finished(&b);
    s.cells = String::from_utf8(b).unwrap();
    true
}
const START_X: f64 = -0.42;
const START_Z: f64 = -0.4234;
const STEP: f64 = 0.1316;
fn lattice(x: f64, z: f64) -> Option<usize> {
    if !x.is_finite() || !z.is_finite() {
        return None;
    }
    let tx = x.floor() as i32;
    let tz = z.floor() as i32;
    let (ox, sx, bx) = match tx {
        -1 => (0.505, 0.54, 0),
        0 => (0.037, 0.08, 4),
        1 => (-0.037, -0.01, 11),
        _ => return None,
    };
    let (oz, sz, bz) = match tz {
        -1 => (0.505, 0.54, 0),
        0 => (0.037, 0.07, 4),
        1 => (0., 0., 11),
        _ => return None,
    };
    let local_x = x - tx as f64;
    let local_z = z - tz as f64;
    let ix = ((local_x - ox) / STEP) as i32;
    let iz = ((local_z - oz) / STEP) as i32;
    let minx = sx + ix as f64 * STEP;
    let minz = sz + iz as f64 * STEP;
    let (gx, gz) = (ix + bx, iz + bz);
    ((0..15).contains(&gx)
        && (0..15).contains(&gz)
        && minx < local_x
        && local_x < minx + 0.07
        && minz < local_z
        && local_z < minz + 0.07)
        .then_some((gz * 15 + gx) as usize)
}
fn reset_box(x: f64, z: f64, f: &str) -> bool {
    let within = |x: f64, z: f64, x0: f64, x1: f64, z0: f64, z1: f64| {
        (x0..=x1).contains(&x) && (z0..=z1).contains(&z)
    };
    if matches!(f, "east" | "west") {
        within(x, z, -0.3125, 0., -0.875, -0.5625) || within(x, z, 1., 1.3125, 1.5625, 1.875)
    } else {
        within(x, z, 1.5625, 1.875, -0.3125, 0.) || within(x, z, -0.875, -0.5625, 1., 1.3125)
    }
}
type Key = (LevelRef, [i32; 3]);
struct Job {
    round: Round,
    search: game::Search,
    last: i64,
}
static JOBS: LazyLock<Mutex<HashMap<Key, Job>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static BUDGET: LazyLock<Mutex<HashMap<LevelRef, (i64, u8)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
pub fn reset() {
    JOBS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    BUDGET.lock().unwrap_or_else(|e| e.into_inner()).clear();
}
fn forget(k: Key) {
    JOBS.lock().unwrap_or_else(|e| e.into_inner()).remove(&k);
}
fn allow(l: LevelRef, t: i64) -> bool {
    let mut b = BUDGET.lock().unwrap_or_else(|e| e.into_inner());
    if b.len() >= 16 && !b.contains_key(&l) {
        return false;
    }
    let entry = b.entry(l).or_insert((t, 0));
    if entry.0 != t {
        *entry = (t, 0)
    }
    if entry.1 >= 2 {
        return false;
    }
    entry.1 += 1;
    true
}
pub fn click(h: &mut dyn ServerHost, e: &mut RightClickBlockEvent<'_>) -> Option<Flow> {
    if e.click.hand != Hand::Main || e.click.stack.is_some() {
        return None;
    }
    let p = h.player(e.click.player)?;
    let l = p.level(h)?;
    let (c, f) = source(h, l, e.click.pos)?;
    if p.is_fake(h) != Some(false) || p.is_spectator(h) != Some(false) {
        return None;
    }
    *e.cancellation_result = InteractionResult::SuccessServer;
    if !intact(h, l, c) {
        return Some(Flow::Cancel);
    }
    let x = e.click.hit.point[0] - c[0] as f64;
    let z = e.click.hit.point[2] - c[2] as f64;
    let Some(be) = h.block_entity(l, c) else {
        return Some(Flow::Cancel);
    };
    let Some(mut s) = be.data(h).and_then(|d| decode(&d)) else {
        return Some(Flow::Cancel);
    };
    let Some(maid) = super::maid_joy::board_passenger(h, l, c)
        .filter(|m| super::owner_id(h, m.id()) == Some(p.uuid()))
    else {
        say(
            h,
            p,
            "\u{8bf7}\u{7b49}\u{4f60}\u{7684}\u{5973}\u{4ec6}\u{4f11}\u{95f2}\u{65f6}\u{5750}\u{5230}\u{68cb}\u{76d8}\u{65c1}\u{3002}",
        );
        return Some(Flow::Cancel);
    };
    let Some(mu) = maid.uuid(h) else {
        return Some(Flow::Cancel);
    };
    if s.owner != 0 && s.owner != p.uuid() {
        return Some(Flow::Cancel);
    }
    if reset_box(x, z, f) || (p.entity().is_shift_key_down(h) == Some(true) && e.click.pos == c) {
        if be.merge_data(h, encode(&Round::default())) == Ok(true) {
            super::maid_joy::game_result(h,l,c,maid,0);
            forget((l, c));
            let _ = p
                .entity()
                .play_sound(h, "minecraft:block.wood.hit", 0.8, 0.7);
        }
        return Some(Flow::Cancel);
    }
    if (s.maid != 0 && s.maid != mu) || s.pending {
        return Some(Flow::Cancel);
    }
    if e.click.hit.face != [0, 1, 0] {
        return Some(Flow::Cancel);
    }
    let Some(cell) = lattice(x, z) else {
        return Some(Flow::Cancel);
    };
    s.owner = p.uuid();
    s.maid = mu;
    if !put(&mut s, cell, b'X') {
        return Some(Flow::Cancel);
    }
    if be.merge_data(h, encode(&s)) == Ok(true) {
        forget((l, c));
        let _ = p
            .entity()
            .play_sound(h, "minecraft:block.wood.hit", 0.8, 1.);
        if game::physical_wins(s.cells.as_bytes(), cell, b'X') {
            game::record_physical_win(h, maid);
            super::maid_joy::game_result(h,l,c,maid,2);
            say(h, p, "\u{4f60}\u{8d62}\u{4e86}\u{ff01}");
        } else if !s.pending {
            say(h, p, "\u{5e73}\u{5c40}\u{3002}");
        }
    }
    Some(Flow::Cancel)
}
pub struct Board;
#[mod_api::horizon_part]
impl BlockPart for Board {}
#[mod_api::horizon_part]
impl BlockEntityPart for Board {
    fn block_entity_ticks(&self, _: &dyn Host, e: &mut BlockEntityTicksEvent<'_>) {
        e.ticks = true;
    }
    fn block_entity_update_tag(&self, e: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(e.entity.nbt.clone())
    }
    fn block_entity_tick(&self, h: &mut dyn ServerHost, e: &mut BlockEntityTickEvent<'_>) {
        *e.reply = BlockEntityTickReply::Unchanged;
        let Some(l) = h.level(h.dimension()) else {
            return;
        };
        let p = e.pos;
        let Some(t) = l.game_time(h) else { return };
        if t % 10 != 0 {
            return;
        }
        let Some((c, f)) = source(h, l, p) else {
            return;
        };
        // Side blocks are non-dropping. If their true centre is missing or has a
        // different facing, remove just that side; never force chunks to load.
        if c != p {
            if l.is_loaded(h, c)
                && (l.block(h, c).is_none_or(|b| b.id(h) != ID) || source(h, l, c) != Some((c, f)))
            {
                let _ = l.destroy_block(h, p, false, None, false);
            }
            return;
        }
        if !loaded(h, l, c) {
            return;
        }
        if !intact(h, l, c) {
            forget((l, c));
            let _ = l.destroy_block(h, c, true, None, false);
            return;
        }
        let Some(mut s) = decode(&e.entity.nbt) else {
            return;
        };
        if !s.pending {
            forget((l, c));
            return;
        }
        let Some(m) = super::maid_joy::board_passenger(h, l, c)
            .filter(|m| m.uuid(h) == Some(s.maid) && super::owner_id(h, m.id()) == Some(s.owner))
        else {
            return;
        };
        let Some(owner) = h
            .player(s.owner)
            .filter(|p| p.level(h) == Some(l) && p.is_spectator(h) == Some(false))
        else {
            return;
        };
        if owner.entity().position(h).is_none_or(|q| {
            (q[0] - c[0] as f64 - 0.5).powi(2)
                + (q[1] - c[1] as f64).powi(2)
                + (q[2] - c[2] as f64 - 0.5).powi(2)
                > 64.
        }) {
            return;
        }
        if !allow(l, t) {
            return;
        }
        let key = (l, c);
        let mut job = JOBS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key)
            .filter(|j| j.round == s);
        if job.is_none() {
            let rank = game::physical_rank(h, m.id());
            let Some(search) = game::Search::new(s.cells.as_bytes(), rank) else {
                return;
            };
            job = Some(Job {
                round: s.clone(),
                search,
                last: t,
            });
        }
        let mut job = job.unwrap();
        job.last = t;
        let Some(cell) = job.search.advance(32) else {
            let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
            if jobs.len() >= 64 {
                if let Some(k) = jobs.iter().min_by_key(|(_, j)| j.last).map(|(k, _)| *k) {
                    jobs.remove(&k);
                }
            }
            jobs.insert(key, job);
            return;
        };
        if put(&mut s, cell, b'O') {
            e.entity.nbt = encode(&s);
            *e.reply = BlockEntityTickReply::Changed;
            h.block_entity_sync(c);
            if let Some(li) = h.living(m) {
                let _ = li.swing(h, Hand::Main, true);
            }
            let _ = m.play_sound(h, "minecraft:block.wood.hit", 0.8, 1.);
            if game::physical_wins(s.cells.as_bytes(), cell, b'O') {
                super::maid_joy::game_result(h,l,c,m,1);
                say(h, owner, "\u{5973}\u{4ec6}\u{8d62}\u{4e86}\u{ff01}");
            } else if game::physical_finished(s.cells.as_bytes()) {
                say(h, owner, "\u{5e73}\u{5c40}\u{3002}");
            }
        }
    }
    fn block_entity_view_distance(
        &self,
        _: &dyn ClientHost,
        e: &mut BlockEntityViewDistanceEvent<'_>,
    ) {
        e.distance = 24.;
    }
    fn block_entity_render_bounding_box(
        &self,
        _: &dyn ClientHost,
        e: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        *e.bounds = [-1., -2., -1., 2., 0.5, 2.];
    }
    fn block_entity_submit(&self, h: &dyn ClientHost, e: &mut BlockEntitySubmitEvent<'_>) {
        if e.state.block().id(h) != ID {
            return;
        }
        let Some(m) = *MESH.lock().unwrap_or_else(|e| e.into_inner()) else {
            return;
        };
        let Some(f) = facing(e.state, h) else { return };
        let y = match f {
            "east" => 90.,
            "south" => 180.,
            "west" => 270.,
            _ => 0.,
        };
        e.draw.push();
        e.draw.rotate_about([0., 1., 0.], y, [0.5, 0., 0.5]);
        let mut drawn = e.draw.model(m[0], 0xffffffff).is_ok();
        e.draw.pop();
        let Some(s) = decode(&e.entity.nbt) else {
            return;
        };
        for (i, mark) in s.cells.bytes().enumerate() {
            let idx = match mark {
                b'X' => 1,
                b'O' => 2,
                _ => continue,
            };
            let x = START_X + STEP * (i % N) as f64;
            let z = START_Z + STEP * (i / N) as f64;
            e.draw.push();
            e.draw.translate([x as f32, 0.1, z as f32]);
            drawn &= e.draw.model(m[idx], 0xffffffff).is_ok();
            e.draw.pop();
        }
        // Geometry is static for a block-entity revision; client invalidates
        // the retained buffer when the synced board payload changes.
        if drawn {
            e.draw.keep();
        }
    }
}
pub fn register(r: &mut dyn Registrar) {
    let i = r.item_key(ID);
    r.item_part(i, BoardItem);
    let kind = r.block_entity_type("gomoku").blocks(&[ID, PART]).build();
    let _ = r.block_entity_part(&kind, Board);
}
#[test]
fn original_lattice_reaches_all_225_in_world_space() {
    for z in 0..15 {
        for x in 0..15 {
            assert_eq!(
                lattice(START_X + STEP * x as f64, START_Z + STEP * z as f64),
                Some(z * 15 + x)
            );
        }
    }
    assert_eq!(lattice(START_X + STEP * 0.5, START_Z), None);
    assert_eq!(lattice(f64::NAN, 0.), None);
    assert!(reset_box(1.7, -0.1, "north"));
    assert!(reset_box(-0.1, -0.7, "east"));
    assert!(!reset_box(0.5, 0.5, "north"));
}
#[test]
fn physical_round_persists_turn_and_checks_replay() {
    let mut s = Round {
        owner: 7,
        maid: 8,
        ..Default::default()
    };
    assert!(put(&mut s, 112, b'X'));
    assert!(!put(&mut s, 113, b'X'));
    assert_eq!(decode(&encode(&s)), Some(s.clone()));
    assert!(put(&mut s, 113, b'O'));
    assert!(!put(&mut s, 113, b'X'));
    assert_eq!(decode(&encode(&s)), Some(s));
}
#[test]
fn part_offsets_are_unique_and_reversible() {
    let center = [-15, 64, 16];
    let points: std::collections::HashSet<_> = SLOTS
        .iter()
        .map(|(_, d)| {
            let q = offset(center, *d);
            assert_eq!(offset(q, [-d[0], -d[1]]), center);
            q
        })
        .collect();
    assert_eq!(points.len(), 8);
    assert!(!points.contains(&center));
}
