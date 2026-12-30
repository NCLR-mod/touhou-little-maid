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
static BOARD:AttachmentType<String>=AttachmentType{
 namespace:"touhou_little_maid",name:"gomoku_board",default:||".".repeat(SIZE),
 codec:Some(AttachmentCodec{encode:|v|Ok([("cells".into(),Tag::String(v.as_str().into()))].into()),
 decode:|d|match d.get(&"cells".into()){Some(Tag::String(s))=>Ok(s.to_string_lossy()),_=>Err(AttachmentError::Decode)}}),
 copy_on_death:false,sync:false
};
pub fn board(host:&mut dyn ServerHost,id:u32)->String {
 let s=BOARD.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or_default();
 normalize(&s)
}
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
fn choose_move(b:&[u8])->Option<usize>{
 if b.len()!=SIZE||finished(b){return None}
 // Exactly one bounded pass over the 225 legal cells. Preserve the
 // current lightweight heuristic rather than importing a heavyweight Java AI.
 (0..SIZE).filter(|i|b[*i]==b'.').max_by_key(|i|{
  let mut trial=b.to_vec();trial[*i]=b'O';
  if wins(&trial,*i,b'O'){return 1_000_000}
  trial[*i]=b'X';
  if wins(&trial,*i,b'X'){return 900_000}
  let mid=(N/2) as i32;
  score(b,*i,b'O')+score(b,*i,b'X')+(2*mid-((*i%N) as i32-mid).abs()-((*i/N) as i32-mid).abs())
 })
}
pub fn play(host:&mut dyn ServerHost,id:u32,cell:usize)->bool {
 let mut b=board(host,id).into_bytes();
 if cell>=SIZE||b[cell]!=b'.'||finished(&b){return false}
 b[cell]=b'X';
 let player_won=wins(&b,cell,b'X');
 if !player_won {if let Some(i)=choose_move(&b){b[i]=b'O';}}
 let saved=BOARD.set(host,Holder::Entity(id),String::from_utf8(b).unwrap_or_default()).is_ok();
 // 原版 GOMOKU_WIN：主人赢一局 +8 好感，冷却 12000 tick
 if saved && player_won && let Some(e)=host.entity(id) {
  super::maid_inventory::favor_apply(host,e,"gomoku",8,12000);
 }
 saved
}
pub fn reset(host:&mut dyn ServerHost,id:u32)->bool {BOARD.set(host,Holder::Entity(id),".".repeat(SIZE)).is_ok()}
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
