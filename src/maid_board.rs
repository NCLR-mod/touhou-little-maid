//! A persistent five-in-a-row game between the owner and the maid.
use mod_api::*;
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
struct BoardState{cells:String,owner_wins:i32}
impl Default for BoardState{
 fn default()->Self{Self{cells:".".repeat(SIZE),owner_wins:0}}
}
fn board_encode(v:&BoardState)->Result<Compound,AttachmentError>{
 Ok([("cells".into(),Tag::String(v.cells.as_str().into())),("owner_wins".into(),Tag::Int(v.owner_wins.max(0)))].into())
}
fn board_decode(d:&Compound)->Result<BoardState,AttachmentError>{
 let Some(Tag::String(s))=d.get(&"cells".into())else{return Err(AttachmentError::Decode)};
 let owner_wins=match d.get(&"owner_wins".into()){Some(Tag::Int(n))=>(*n).max(0),_=>0};
 Ok(BoardState{cells:normalize(&s.to_string_lossy()),owner_wins})
}
static BOARD:AttachmentType<BoardState>=AttachmentType{
 namespace:"touhou_little_maid",name:"gomoku_board",default:BoardState::default,
 codec:Some(AttachmentCodec{encode:board_encode,decode:board_decode}),
 copy_on_death:false,sync:false
};
fn load(host:&mut dyn ServerHost,id:u32)->Option<BoardState>{
 // A read failure must not silently reset a previously saved chess record.
 Some(BOARD.get_existing(host,Holder::Entity(id)).ok()?.unwrap_or_default())
}
pub fn snapshot(host:&mut dyn ServerHost,id:u32)->(String,i32){
 let s=load(host,id).unwrap_or_default();
 (normalize(&s.cells),s.owner_wins)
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
fn apply_cell(state:&mut BoardState,cell:usize)->Option<bool>{
 let mut b=normalize(&state.cells).into_bytes();
 if cell>=SIZE||b[cell]!=b'.'||finished(&b){return None}
 b[cell]=b'X';let player_won=wins(&b,cell,b'X');
 if player_won{state.owner_wins=state.owner_wins.saturating_add(1);}
 else if let Some(i)=choose_move_rank(&b,rank(state.owner_wins)){b[i]=b'O';}
 state.cells=String::from_utf8(b).ok()?;
 Some(player_won)
}
pub fn play(host:&mut dyn ServerHost,id:u32,cell:usize)->bool {
 let Some(mut state)=load(host,id)else{return false};
 let Some(player_won)=apply_cell(&mut state,cell)else{return false};
 // Cells and learned skill are one saved attachment. Until that write
 // succeeds, neither the win count nor the existing favor reward is credited.
 let saved=BOARD.set(host,Holder::Entity(id),state).is_ok();
 if saved&&player_won&&let Some(e)=host.entity(id){
  super::maid_inventory::favor_apply(host,e,"gomoku",8,12000);
 }
 saved
}
pub fn reset(host:&mut dyn ServerHost,id:u32)->bool {
 let Some(mut state)=load(host,id)else{return false};
 state.cells=".".repeat(SIZE);BOARD.set(host,Holder::Entity(id),state).is_ok()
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
  let s=BoardState{cells:".".repeat(SIZE),owner_wins:25};assert_eq!(board_decode(&board_encode(&s).unwrap()).unwrap(),s);
 }
 #[test]fn owner_victory_only_advances_once_and_maid_win_does_not(){
  let mut b=vec![b'.';SIZE];for i in 0..4{b[i]=b'X'}
  let mut s=BoardState{cells:String::from_utf8(b).unwrap(),owner_wins:2};
  assert_eq!(apply_cell(&mut s,4),Some(true));assert_eq!(s.owner_wins,3);assert_eq!(rank(s.owner_wins),2);
  assert_eq!(apply_cell(&mut s,5),None);assert_eq!(s.owner_wins,3);
  let mut b=vec![b'.';SIZE];for i in 0..4{b[i]=b'O'}
  s.cells=String::from_utf8(b).unwrap();assert_eq!(apply_cell(&mut s,6),Some(false));assert_eq!(s.owner_wins,3);assert!(finished(s.cells.as_bytes()));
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
