//! A persistent five-in-a-row game between the owner and the maid.
use mod_api::*;
use std::{collections::HashMap,sync::{LazyLock,Mutex}};
pub const N:usize=15;
pub const SIZE:usize=N*N;
const LEGACY_N:usize=9;

// The existing real container only has 90 slots. Encode board coordinates
// into the first 25 existing slots and hotbar selectors, not 225 fake slots.
pub fn wire_cell(cell:usize)->Option<(usize,u8)>{
 (cell<SIZE).then(||(cell/9,(cell%9) as u8))
}
pub fn cell_from_wire(slot:usize,button:i32)->Option<usize>{
 if slot>=SIZE.div_ceil(9)||!(0..9).contains(&button){return None}
 let cell=slot*9+button as usize;
 (cell<SIZE).then_some(cell)
}
#[derive(Clone,Debug,PartialEq,Eq)]
struct BoardState{cells:String,owner_wins:i32,pending:bool,latest:Option<usize>}
impl Default for BoardState{
 fn default()->Self{Self{cells:".".repeat(SIZE),owner_wins:0,pending:false,latest:None}}
}
fn board_encode(v:&BoardState)->Result<Compound,AttachmentError>{
 Ok([("cells".into(),Tag::String(v.cells.as_str().into())),("owner_wins".into(),Tag::Int(v.owner_wins.max(0))),("pending".into(),Tag::Int(i32::from(v.pending))),("latest".into(),Tag::Int(v.latest.map_or(-1,|i|i as i32)))].into())
}
fn board_decode(d:&Compound)->Result<BoardState,AttachmentError>{
 let Some(Tag::String(s))=d.get(&"cells".into())else{return Err(AttachmentError::Decode)};
 let owner_wins=match d.get(&"owner_wins".into()){Some(Tag::Int(n))=>(*n).max(0),_=>0};
 let cells=normalize(&s.to_string_lossy());
 let latest=match d.get(&"latest".into()){Some(Tag::Int(n))=>usize::try_from(*n).ok().filter(|i|*i<SIZE&&cells.as_bytes()[*i]!=b'.'),_=>None};
 let pending=matches!(d.get(&"pending".into()),Some(Tag::Int(1)))&&latest.is_some_and(|i|cells.as_bytes()[i]==b'X')&&!finished(cells.as_bytes());
 Ok(BoardState{cells,owner_wins,pending,latest})
}
static BOARD:AttachmentType<BoardState>=AttachmentType{
 namespace:"touhou_little_maid",name:"gomoku_board",default:BoardState::default,
 codec:Some(AttachmentCodec{encode:board_encode,decode:board_decode}),
 copy_on_death:false,sync:false
};
pub(crate) fn portable_save(h:&mut dyn ServerHost,id:u32)->Option<Option<Compound>>{
 BOARD.get_existing(h,Holder::Entity(id)).ok()?.map(|v|board_encode(&v)).transpose().ok()
}
pub(crate) fn portable_load(h:&mut dyn ServerHost,id:u32,d:&Compound)->Result<(),()>{
 let Some(Tag::String(cells))=d.get(&"cells".into())else{return Err(())};
 if !valid(&cells.to_string_lossy()){return Err(())}
 let v=board_decode(d).map_err(|_|())?;
 BOARD.set(h,Holder::Entity(id),v).map_err(|_|())
}
fn load(host:&mut dyn ServerHost,id:u32)->Option<BoardState>{
 // A read failure must not silently reset a previously saved chess record.
 Some(BOARD.get_existing(host,Holder::Entity(id)).ok()?.unwrap_or_default())
}
pub fn snapshot(host:&mut dyn ServerHost,id:u32)->(String,i32,bool,i32){
 let s=load(host,id).unwrap_or_default();
 (normalize(&s.cells),s.owner_wins,s.pending,s.latest.map_or(-1,|i|i as i32))
}
/// Original MaidGomokuAI thresholds count times the OWNER defeated the maid,
/// not the maid's own wins; BlockGomoku increments only on owner victory.
pub fn rank(wins:i32)->u8{match wins.max(0){0..=2=>1,3..=8=>2,9..=24=>3,_=>4}}
fn search_limits(rank:u8)->(u8,usize,u32){match rank{1=>(1,1,0),2=>(2,4,64),3=>(3,5,128),_=>(4,6,224)}}
fn valid_markers(s:&str)->bool{s.bytes().all(|b|matches!(b,b'.'|b'X'|b'O'))}
fn valid(s:&str)->bool{s.len()==SIZE&&valid_markers(s)}
fn normalize(s:&str)->String{
 if valid(s){return s.to_owned()}
 let mut board=vec![b'.';SIZE];
 if s.len()==LEGACY_N*LEGACY_N&&valid_markers(s){
  // Center the old 9×9 board instead of silently losing a saved game.
  let offset=(N-LEGACY_N)/2;
  for y in 0..LEGACY_N{
   let a=y*LEGACY_N;let b=(y+offset)*N+offset;
   board[b..b+LEGACY_N].copy_from_slice(&s.as_bytes()[a..a+LEGACY_N]);
  }
 }
 String::from_utf8(board).unwrap_or_else(|_|".".repeat(SIZE))
}
fn wins(b:&[u8],i:usize,who:u8)->bool {
 if b.len()!=SIZE||i>=SIZE||b[i]!=who||!matches!(who,b'X'|b'O'){return false}
 let x=(i%N) as i32;let y=(i/N) as i32;
 [(1,0),(0,1),(1,1),(1,-1)].into_iter().any(|(dx,dy)|{
  let mut count=1;
  for sign in [-1,1] {
   let (mut xx,mut yy)=(x+dx*sign,y+dy*sign);
   while xx>=0&&yy>=0&&xx<N as i32&&yy<N as i32&&b[(yy as usize)*N+xx as usize]==who {
    count+=1;xx+=dx*sign;yy+=dy*sign;
   }
  }
  count>=5
 })
}
fn finished(b:&[u8])->bool {
 !b.contains(&b'.') || (0..SIZE).any(|i|b[i]!=b'.'&&wins(b,i,b[i]))
}
fn score(b:&[u8],i:usize,who:u8)->i32 {
 let x=(i%N) as i32;let y=(i/N) as i32;
 let mut total=0;
 for (dx,dy) in [(1,0),(0,1),(1,1),(1,-1)] {
  let mut n=0;let mut open=0;
  for sign in [-1,1] {
   let (mut xx,mut yy)=(x+dx*sign,y+dy*sign);
   while xx>=0&&yy>=0&&xx<N as i32&&yy<N as i32&&b[yy as usize*N+xx as usize]==who {
    n+=1;xx+=dx*sign;yy+=dy*sign;
   }
   if xx>=0&&yy>=0&&xx<N as i32&&yy<N as i32&&b[yy as usize*N+xx as usize]==b'.'{open+=1;}
  }
  total+=match (n,open){(_,0)=>0,(4..,_)=>100000,(3,2)=>6000,(3,1)=>900,(2,2)=>400,(2,1)=>90,(1,2)=>30,_=>5};
 }
 total
}
fn other(side:u8)->u8{if side==b'O'{b'X'}else{b'O'}}
const WIN_SCORE:i32=1_000_000;
fn candidate_order(b:&[u8],side:u8,cap:usize)->Vec<usize>{
 let mut trial=b.to_vec();let opp=other(side);let mut blocks=Vec::new();let mut scored=Vec::new();let mid=(N/2)as i32;
 for i in 0..SIZE{
  if b[i]!=b'.'{continue}
  trial[i]=side;if wins(&trial,i,side){return vec![i]}
  trial[i]=opp;let blocking=wins(&trial,i,opp);trial[i]=b'.';
  let bias=2*mid-((i%N)as i32-mid).abs()-((i/N)as i32-mid).abs();
  let val=score(b,i,side)+score(b,i,opp)+bias;
  if blocking{blocks.push((val,i));}else{scored.push((val,i));}
 }
 let mut list=if blocks.is_empty(){scored}else{blocks};
 list.sort_unstable_by(|a,b|b.cmp(a));list.truncate(cap);
 list.into_iter().map(|(_,i)|i).collect()
}
fn evaluate(b:&[u8],side:u8)->i32{
 let mut best=[0;2];let mut second=[0;2];
 for i in 0..SIZE{if b[i]!=b'.'{continue}
  for (k,who) in [side,other(side)].into_iter().enumerate(){
   let n=score(b,i,who);if n>best[k]{second[k]=best[k];best[k]=n;}else if n>second[k]{second[k]=n;}
  }
 }
 (best[0]+second[0]/4)-(best[1]+second[1]/4)
}
// Small, deterministic, strictly bounded negamax adaptation (not upstream
// Java search): deeper ranks explore more replies, including immediate threats.
#[cfg(test)]
fn negamax(b:&mut [u8],side:u8,depth:u8,cap:usize,budget:&mut u32,mut alpha:i32,beta:i32)->i32{
 if *budget==0{return evaluate(b,side)}
 *budget-=1;
 if depth==0{return evaluate(b,side)}
 let ordered=candidate_order(b,side,cap);
 if ordered.is_empty(){return 0}
 let mut best=-WIN_SCORE;
 for i in ordered{
  b[i]=side;
  let v=if wins(b,i,side){WIN_SCORE+i32::from(depth)}else{-negamax(b,other(side),depth-1,cap,budget,-beta,-alpha)};
  b[i]=b'.';best=best.max(v);alpha=alpha.max(best);
  if alpha>=beta||*budget==0{break}
 }
 best
}
#[cfg(test)]
fn choose_move_rank(b:&[u8],rank:u8)->Option<usize>{
 if b.len()!=SIZE||finished(b){return None}
 let (depth,cap,mut budget)=search_limits(rank);
 let order=candidate_order(b,b'O',cap);let first=*order.first()?;
 if depth==1||order.len()==1{return Some(first)}
 let mut trial=b.to_vec();let mut best=first;let mut value=-WIN_SCORE;
 for i in order{
  trial[i]=b'O';
  let v=if wins(&trial,i,b'O'){WIN_SCORE+1}else{-negamax(&mut trial,b'X',depth-1,cap,&mut budget,-WIN_SCORE-10,WIN_SCORE+10)};
  trial[i]=b'.';if v>value{value=v;best=i;}
  if budget==0{break}
 }
 Some(best)
}
#[cfg(test)]fn choose_move(b:&[u8])->Option<usize>{choose_move_rank(b,1)}
// Original TileEntityGomoku persists PlayerTurn, ChessCounter and
// LatestChessPoint. Instead of trusting a client AI packet as the Java
// implementation does, NCLR computes the same prior bounded search locally,
// cooperatively across updates. No WASM wall clock or background threads.
struct Frame {
 side:u8,depth:u8,alpha:i32,beta:i32,best:i32,
 order:Option<Vec<usize>>,next:usize,incoming:usize,
}
impl Frame {
 fn new(side:u8,depth:u8,alpha:i32,beta:i32,incoming:usize)->Self{
  Self{side,depth,alpha,beta,best:-WIN_SCORE,order:None,next:0,incoming}
 }
}
pub(crate) struct Search {
 board:Vec<u8>,root:Vec<usize>,next:usize,depth:u8,cap:usize,budget:u32,
 best:usize,value:i32,stack:Vec<Frame>,done:bool,
}
impl Search {
 pub(crate) fn new(b:&[u8],r:u8)->Option<Self>{
  if b.len()!=SIZE||finished(b){return None}
  let (depth,cap,budget)=search_limits(r);let root=candidate_order(b,b'O',cap);let best=*root.first()?;
  let done=depth==1||root.len()==1;
  Some(Self{board:b.to_vec(),root,next:0,depth,cap,budget,best,value:-WIN_SCORE,stack:Vec::new(),done})
 }
 fn root_value(&mut self,i:usize,v:i32){
  if v>self.value{self.value=v;self.best=i}
  if self.next>=self.root.len()||self.budget==0{self.done=true}
 }
 fn finish_frame(&mut self,v:i32){
  let f=self.stack.pop().expect("active frame");self.board[f.incoming]=b'.';
  let v=-v;
  if let Some(p)=self.stack.last_mut(){p.best=p.best.max(v);p.alpha=p.alpha.max(p.best);}
  else{self.root_value(f.incoming,v);}
 }
 // Each operation performs at most one candidate scan OR evaluation, or
 // advances one branch. Global node budget stays identical to the previous AI.
 pub(crate) fn advance(&mut self,ops:usize)->Option<usize>{
  for _ in 0..ops{
   if self.done{return Some(self.best)}
   if self.stack.is_empty(){
    let i=self.root[self.next];self.next+=1;self.board[i]=b'O';
    if wins(&self.board,i,b'O'){self.board[i]=b'.';self.root_value(i,WIN_SCORE+1);}
    else{self.stack.push(Frame::new(b'X',self.depth-1,-WIN_SCORE-10,WIN_SCORE+10,i));}
    continue
   }
   let f=self.stack.last_mut().unwrap();
   if f.order.is_none(){
    if self.budget==0{let v=evaluate(&self.board,f.side);self.finish_frame(v);continue}
    self.budget-=1;
    if f.depth==0{let v=evaluate(&self.board,f.side);self.finish_frame(v);continue}
    let order=candidate_order(&self.board,f.side,self.cap);
    if order.is_empty(){self.finish_frame(0);continue}
    f.order=Some(order);continue
   }
   let order=f.order.as_ref().unwrap();
   // The original recursive loop visits at least its first child even
   // when entering the node consumed the very last budget token.
   if f.next>=order.len()||(f.next>0&&(f.alpha>=f.beta||self.budget==0)){
    let v=f.best;self.finish_frame(v);continue
   }
   let i=order[f.next];f.next+=1;self.board[i]=f.side;
   if wins(&self.board,i,f.side){
    self.board[i]=b'.';f.best=f.best.max(WIN_SCORE+i32::from(f.depth));f.alpha=f.alpha.max(f.best);
   }else{
    let child=Frame::new(other(f.side),f.depth-1,-f.beta,-f.alpha,i);self.stack.push(child);
   }
  }
  self.done.then_some(self.best)
 }
}
struct Job{uuid:u128,owner:u128,state:BoardState,search:Search,last:i64}
static JOBS:LazyLock<Mutex<HashMap<u32,Job>>>=LazyLock::new(||Mutex::new(HashMap::new()));
fn jobs()->std::sync::MutexGuard<'static,HashMap<u32,Job>>{JOBS.lock().unwrap_or_else(|e|e.into_inner())}
pub fn clear_jobs(){jobs().clear()}
pub fn forget(id:u32){jobs().remove(&id);}
fn apply_cell(state:&mut BoardState,cell:usize)->Option<bool>{
 let mut b=normalize(&state.cells).into_bytes();
 if state.pending||cell>=SIZE||b[cell]!=b'.'||finished(&b){return None}
 b[cell]=b'X';state.latest=Some(cell);let player_won=wins(&b,cell,b'X');
 if player_won{state.owner_wins=state.owner_wins.saturating_add(1);}
 state.pending=!player_won&&b.contains(&b'.');
 state.cells=String::from_utf8(b).ok()?;
 Some(player_won)
}
fn apply_ai(state:&mut BoardState,cell:usize)->bool{
 let mut b=state.cells.as_bytes().to_vec();
 if !state.pending||cell>=SIZE||b.len()!=SIZE||b[cell]!=b'.'||finished(&b){return false}
 b[cell]=b'O';state.latest=Some(cell);state.pending=false;
 state.cells=String::from_utf8(b).expect("ASCII board");true
}
pub fn play(host:&mut dyn ServerHost,id:u32,cell:usize,rank_particle:Option<ParticleKey>)->bool{
 let Some(mut state)=load(host,id)else{return false};
 let old_rank=rank(state.owner_wins);
 let Some(player_won)=apply_cell(&mut state,cell)else{return false};
 let promoted=rank(state.owner_wins)>old_rank;
 // Persist the owner's move before AI search; no client-provided AI move.
 if BOARD.set(host,Holder::Entity(id),state).is_err(){return false}
 forget(id);
 if let Some(e)=host.entity(id){
  let _=e.play_sound(host,"minecraft:block.wood.hit",0.8,1.);
  if player_won{
   super::maid_inventory::favor_apply(host,e,"gomoku",8,12000);
   if promoted{
    if let (Some(k),Some(l),Some(at))=(rank_particle,e.level(host),e.position(host)){
     let _=l.send_particles(host,&ParticleOptions::simple(k),None,[at[0],at[1]+1.5,at[2]],[0.3,0.3,0.3],0.04,8);
    }
   }
  }
 }
 true
}
/// Only an already verified, reachable owner's active board menu calls this.
pub fn tick(host:&mut dyn ServerHost,e:EntityRef,owner:u128)->bool{
 let id=e.id();
 let (Some(uuid),Some(now))=(e.uuid(host),e.level(host).and_then(|l|l.game_time(host)))else{return false};
 if super::owner_id(host,id)!=Some(owner)||super::maid_inventory::work_mode(host,id)!=21{return false}
 let Some(mut state)=load(host,id)else{return false};
 if !state.pending{forget(id);return false}
 let mut job=jobs().remove(&id).filter(|j|j.uuid==uuid&&j.owner==owner&&j.state==state);
 if job.is_none(){
  let Some(search)=Search::new(state.cells.as_bytes(),rank(state.owner_wins))else{return false};
  job=Some(Job{uuid,owner,state:state.clone(),search,last:now});
 }
 let mut job=job.unwrap();job.last=now;
 let Some(cell)=job.search.advance(32)else{
  let mut all=jobs();
  if all.len()>=64{if let Some(&old)=all.iter().min_by_key(|(id,j)|(j.last,**id)).map(|(i,_)|i){all.remove(&old);}}
  all.insert(id,job);return false
 };
 if !apply_ai(&mut state,cell)||BOARD.set(host,Holder::Entity(id),state).is_err(){return false}
 if let Some(li)=host.living(e){let _=li.swing(host,Hand::Main,true);}
 let _=e.play_sound(host,"minecraft:block.wood.hit",0.8,1.);
 true
}
pub fn reset(host:&mut dyn ServerHost,id:u32)->bool {
 let Some(mut state)=load(host,id)else{return false};
 state.cells=".".repeat(SIZE);state.pending=false;state.latest=None;
 if BOARD.set(host,Holder::Entity(id),state).is_err(){return false}
 forget(id);
 if let Some(e)=host.entity(id){let _=e.play_sound(host,"minecraft:block.wood.hit",0.6,0.7);}
 true
}
pub(crate) fn physical_finished(b:&[u8])->bool{finished(b)}
pub(crate) fn physical_wins(b:&[u8],i:usize,who:u8)->bool{wins(b,i,who)}
pub(crate) fn physical_rank(h:&mut dyn ServerHost,id:u32)->u8{load(h,id).map_or(1,|s|rank(s.owner_wins))}
pub(crate) fn record_physical_win(h:&mut dyn ServerHost,e:EntityRef){
 let Some(mut s)=load(h,e.id())else{return};
 let before=rank(s.owner_wins);s.owner_wins=s.owner_wins.saturating_add(1);let after=rank(s.owner_wins);
 if BOARD.set(h,Holder::Entity(e.id()),s).is_ok(){
  super::maid_inventory::favor_apply(h,e,"gomoku",8,12000);
  if after>before{let _=e.play_sound(h,"minecraft:entity.player.levelup",0.8,1.);}
 }
}
pub fn result(b:&str)->&'static str {
 if !valid(b){return ""}
 let bytes=b.as_bytes();
 for i in 0..SIZE {if bytes[i]!=b'.'&&wins(bytes,i,bytes[i]){return if bytes[i]==b'X'{"你赢了"}else{"酒狐赢了"}}}
 if !bytes.contains(&b'.'){"平局"}else{"轮到你落子"}
}

#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn original_board_and_wire_reaches_all_cells(){
  assert_eq!((N,SIZE),(15,225));
  let wires:std::collections::HashSet<_>=(0..SIZE).map(|i|{
   let (slot,hotbar)=wire_cell(i).unwrap();assert_eq!(cell_from_wire(slot,hotbar as i32),Some(i));(slot,hotbar)
  }).collect();
  assert_eq!(wires.len(),225);assert!(wire_cell(225).is_none());
  assert!(cell_from_wire(25,0).is_none());assert!(cell_from_wire(0,9).is_none());assert!(cell_from_wire(0,-1).is_none());
 }
 #[test]fn original_board_edge_wins_and_legacy_state(){
  let mut old=vec![b'.';81];for i in 0..5{old[i]=b'X'};old[80]=b'O';
  let upgraded=normalize(&String::from_utf8(old).unwrap());
  let b=upgraded.as_bytes();assert_eq!(b.len(),SIZE);
  assert_eq!(b[3*N+3],b'X');assert_eq!(b[11*N+11],b'O');assert!(wins(b,3*N+7,b'X'));
  assert_eq!(normalize(&upgraded),upgraded);assert!(normalize("corrupt").bytes().all(|v|v==b'.'));
  let mut b=vec![b'.';SIZE];for i in 0..5{b[(10+i)*N+14-i]=b'O'}
  assert!(wins(&b,14*N+10,b'O'));assert!(finished(&b));assert!(choose_move(&b).is_none());
 }
 #[test]fn ai_takes_a_win_before_blocking_and_blocks_actual_threat(){
  let mut b=vec![b'.';SIZE];
  for x in 0..4{b[7*N+x]=b'X'};assert_eq!(choose_move(&b),Some(7*N+4));
  for x in 0..4{b[14*N+x]=b'O'};assert_eq!(choose_move(&b),Some(14*N+4));
 }
}

#[cfg(test)]
mod rank_tests{
 use super::*;
 #[test]fn original_owner_win_rank_steps_and_codec_compatibility(){
  assert_eq!([0,2,3,8,9,24,25].map(rank),[1,1,2,2,3,3,4]);
  let legacy:Compound=[("cells".into(),Tag::String(".".repeat(81).as_str().into()))].into();
  let l=board_decode(&legacy).unwrap();assert_eq!(l.owner_wins,0);assert_eq!(l.cells.len(),225);
  let s=BoardState{owner_wins:25,..BoardState::default()};assert_eq!(board_decode(&board_encode(&s).unwrap()).unwrap(),s);
 }
 #[test]fn owner_victory_only_advances_once_and_maid_win_does_not(){
  let mut b=vec![b'.';SIZE];for i in 0..4{b[i]=b'X'}
  let mut s=BoardState{cells:String::from_utf8(b).unwrap(),owner_wins:2,..BoardState::default()};
  assert_eq!(apply_cell(&mut s,4),Some(true));assert_eq!(s.owner_wins,3);assert_eq!(rank(s.owner_wins),2);
  assert_eq!(apply_cell(&mut s,5),None);assert_eq!(s.owner_wins,3);
  let mut b=vec![b'.';SIZE];for i in 0..4{b[i]=b'O'}
  s.cells=String::from_utf8(b).unwrap();assert_eq!(apply_cell(&mut s,6),Some(false));assert!(s.pending);assert!(apply_ai(&mut s,4));assert_eq!(s.owner_wins,3);assert!(finished(s.cells.as_bytes()));
 }
 #[test]fn every_rank_takes_immediate_wins_and_blocks_and_search_has_hard_cap(){
  let mut b=vec![b'.';SIZE];for i in 0..4{b[7*N+i]=b'X';}
  for r in 1..=4{assert_eq!(choose_move_rank(&b,r),Some(7*N+4));}
  for i in 0..4{b[14*N+i]=b'O';}
  for r in 1..=4{assert_eq!(choose_move_rank(&b,r),Some(14*N+4));}
  let mut trial=vec![b'.';SIZE];trial[7*N+7]=b'X';let original=trial.clone();
  let mut budget=3;let _=negamax(&mut trial,b'O',4,6,&mut budget,-WIN_SCORE-10,WIN_SCORE+10);assert_eq!(trial,original);assert_eq!(budget,0);
  assert!(search_limits(2).0<search_limits(3).0&&search_limits(3).0<search_limits(4).0);
 }
}

#[test]fn persisted_turn_locks_double_click_and_records_latest(){
 let mut s=BoardState::default();
 assert_eq!(apply_cell(&mut s,112),Some(false));assert_eq!(s.latest,Some(112));assert!(s.pending);
 assert_eq!(apply_cell(&mut s,113),None);
 let before=s.clone();
 let mut reopened=board_decode(&board_encode(&s).unwrap()).unwrap();assert_eq!(reopened,before);
 assert!(!apply_ai(&mut reopened,112));assert!(reopened.pending);
 assert!(apply_ai(&mut reopened,113));assert_eq!(reopened.latest,Some(113));assert!(!reopened.pending);
 assert!(!apply_ai(&mut reopened,114));assert_eq!(apply_cell(&mut reopened,114),Some(false));
}
#[test]fn cooperative_search_matches_prior_ai_all_ranks(){
 let mut scenarios=Vec::new();
 for moves in [vec![112],vec![112,113,97,98,127,128,81],vec![0,1,15,16,30,31,60],vec![112,114,98,126,99,111,130,117,95,101,145]]{
  let mut b=vec![b'.';SIZE];for (n,&i) in moves.iter().enumerate(){b[i]=if n%2==0{b'X'}else{b'O'};}
  scenarios.push(b);
 }
 for r in 1..=4{for b in &scenarios{
  let old=choose_move_rank(b,r);let mut j=Search::new(b,r).unwrap();
  let mut result=None;
  for _ in 0..2000{if let Some(m)=j.advance(1){result=Some(m);break}}
  assert_eq!(result,old,"rank {r}");assert_eq!(&j.board,b);
 }}
}

#[test]fn invalid_pending_metadata_cannot_replay_or_replace_a_move(){
 let mut s=BoardState::default();
 let _=apply_cell(&mut s,112);
 let mut tag=board_encode(&s).unwrap();
 tag.insert("latest".into(),Tag::Int(225));
 assert!(!board_decode(&tag).unwrap().pending);
 tag.insert("latest".into(),Tag::Int(113));
 assert!(!board_decode(&tag).unwrap().pending);
 assert_eq!(board_decode(&tag).unwrap().latest,None);
}

#[test]
#[ignore="manual native comparison, not a WASM timing test"]
fn compare_previous_whole_search_to_slice(){
 use std::time::{Duration,Instant};
 let mut worst_whole=Duration::ZERO;let mut worst_slice=Duration::ZERO;
 let mut whole_total=Duration::ZERO;let mut split_total=Duration::ZERO;let mut total_steps=0;
 for seed in 1..=12u64{
  let mut rng=seed;let mut b=vec![b'.';SIZE];
  for n in 0..31{
   let mut i;loop{rng=rng.wrapping_mul(6364136223846793005).wrapping_add(1);i=((rng>>32)as usize)%SIZE;if b[i]==b'.'{break}}
   b[i]=if n%2==0{b'X'}else{b'O'};
  }
  if finished(&b){continue}
  for _ in 0..3{
   let t=Instant::now();let old=choose_move_rank(&b,4);let whole=t.elapsed();whole_total+=whole;worst_whole=worst_whole.max(whole);
   let t=Instant::now();let mut job=Search::new(&b,4).unwrap();let dt=t.elapsed();split_total+=dt;worst_slice=worst_slice.max(dt);
   loop{let t=Instant::now();let r=job.advance(32);let dt=t.elapsed();split_total+=dt;worst_slice=worst_slice.max(dt);total_steps+=1;if let Some(m)=r{assert_eq!(Some(m),old);break}}
  }
 }
 println!("whole worst {:?}, split worst {:?}; total whole {:?}, split {:?}, {} slices",worst_whole,worst_slice,whole_total,split_total,total_steps);
}

#[test]fn portable_board_real_attachment_roundtrip_preserves_rank_and_pending_move(){
 // FakeHost's attachment store is one host backing, so use a fresh host
 // for the destination rather than modeling two live entities in one fake.
 let mut h=mod_api::testing::FakeHost::new();h.level.entity(811,"minecraft:villager").living=true;
 let mut dest=mod_api::testing::FakeHost::new();dest.level.entity(812,"minecraft:villager").living=true;
 let mut s=BoardState::default();s.owner_wins=25;assert_eq!(apply_cell(&mut s,112),Some(false));
 BOARD.set(&mut h as &mut dyn ServerHost,Holder::Entity(811),s.clone()).unwrap();
 let saved=portable_save(&mut h,811).unwrap().unwrap();
 assert_eq!(portable_save(&mut dest,812),Some(None));
 portable_load(&mut dest,812,&saved).unwrap();
 assert_eq!(BOARD.get_existing(&mut dest as &mut dyn ServerHost,Holder::Entity(812)).unwrap(),Some(s.clone()));
 let mut bad=saved;bad.insert("cells".into(),Tag::String("bad".into()));
 assert!(portable_load(&mut dest,812,&bad).is_err());
 assert_eq!(BOARD.get_existing(&mut dest as &mut dyn ServerHost,Holder::Entity(812)).unwrap(),Some(s));
}
