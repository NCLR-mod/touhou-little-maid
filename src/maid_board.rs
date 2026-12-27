//! A persistent five-in-a-row game between the owner and the maid.
use mod_api::*;
const N:usize=9;
const SIZE:usize=N*N;
static BOARD:AttachmentType<String>=AttachmentType{
 namespace:"touhou_little_maid",name:"gomoku_board",default:||".".repeat(SIZE),
 codec:Some(AttachmentCodec{encode:|v|Ok([("cells".into(),Tag::String(v.as_str().into()))].into()),
 decode:|d|match d.get(&"cells".into()){Some(Tag::String(s))=>Ok(s.to_string_lossy()),_=>Err(AttachmentError::Decode)}}),
 copy_on_death:false,sync:false
};
pub fn board(host:&mut dyn ServerHost,id:u32)->String {
 let s=BOARD.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or_default();
 if valid(&s){s}else{".".repeat(SIZE)}
}
fn valid(s:&str)->bool{s.len()==SIZE&&s.bytes().all(|b|matches!(b,b'.'|b'X'|b'O'))}
fn wins(b:&[u8],i:usize,who:u8)->bool {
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
pub fn play(host:&mut dyn ServerHost,id:u32,cell:usize)->bool {
 let mut b=board(host,id).into_bytes();
 if cell>=SIZE||b[cell]!=b'.'||finished(&b){return false}
 b[cell]=b'X';
 let player_won=wins(&b,cell,b'X');
 if !player_won {
  let choice=(0..SIZE).filter(|i|b[*i]==b'.').max_by_key(|i|{
   let mut trial=b.clone();trial[*i]=b'O';
   if wins(&trial,*i,b'O'){return 1_000_000}
   trial[*i]=b'X';
   if wins(&trial,*i,b'X'){return 900_000}
   score(&b,*i,b'O')+score(&b,*i,b'X')+(8-((*i%N) as i32-4).abs()-((*i/N) as i32-4).abs())
  });
  if let Some(i)=choice{b[i]=b'O';}
 }
 let saved=BOARD.set(host,Holder::Entity(id),String::from_utf8(b).unwrap_or_default()).is_ok();
 // 原版 GOMOKU_WIN：主人赢一局 +8 好感，冷却 12000 tick
 if player_won && let Some(e)=host.entity(id) {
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
