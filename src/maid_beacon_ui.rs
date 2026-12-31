//! Source 300x113 lamp GUI, exact texture regions, server-issued session and
//! bounded action messages. No client-supplied coordinates or power amount.
use mod_api::*;
use std::{collections::HashMap,sync::{Mutex,atomic::{AtomicU64,Ordering}}};
use super::maid_beacon::{self,State,MAX};
const SCREEN:&str="touhou_little_maid:maid_beacon";
const BG:&str="touhou_little_maid:gui/sprites/maid_beacon";
const NAMES:[&str;5]=["speed","fire_resistance","strength","resistance","regeneration"];
static NEXT:AtomicU64=AtomicU64::new(1);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct View{nonce:u64,seq:u32,open:bool,valid:bool,power:i32,player:i32,effect:i32,overflow:bool}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Request{nonce:u64,seq:u32,op:u8}
struct Session{pos:[i32;3],dim:String,instance:i64,view:View,last:i64}
#[derive(Default)]
struct Client{view:Option<View>,pending:Option<View>,request:Option<Request>,wait:u32,ticks:u32}
static CLIENT:Mutex<Client>=Mutex::new(Client{view:None,pending:None,request:None,wait:0,ticks:0});
static SESSIONS:Mutex<Option<HashMap<u128,Session>>>=Mutex::new(None);
static OPEN:Mutex<Option<ToClient<Vec<u8>>>>=Mutex::new(None);
static ACTION:Mutex<Option<ToServer<Vec<u8>>>>=Mutex::new(None);
fn lock<T>(m:&Mutex<T>)->std::sync::MutexGuard<'_,T>{m.lock().unwrap_or_else(|e|e.into_inner())}
pub fn reset_server(){*lock(&SESSIONS)=None;}
pub fn reset_client(){*lock(&CLIENT)=Client::default();}
pub fn forget_player(id:u128){if let Some(m)=lock(&SESSIONS).as_mut(){m.remove(&id);}}
fn put(id:u128,s:Session){
 let mut m=lock(&SESSIONS);let m=m.get_or_insert_with(HashMap::new);
 if m.len()>=64&&!m.contains_key(&id){if let Some(k)=m.iter().min_by_key(|(_,s)|s.last).map(|(k,_)|*k){m.remove(&k);}}
 m.insert(id,s);
}
fn take<const N:usize>(b:&mut &[u8])->Option<[u8;N]>{let(v,r)=b.split_at_checked(N)?;*b=r;v.try_into().ok()}
fn encode(v:View)->Vec<u8>{
 let mut b=b"MBV1".to_vec();b.extend(v.nonce.to_le_bytes());b.extend(v.seq.to_le_bytes());b.extend([v.open as u8,v.valid as u8,v.overflow as u8]);b.extend(v.power.to_le_bytes());b.extend(v.player.to_le_bytes());b.extend(v.effect.to_le_bytes());b
}
fn decode(mut b:&[u8])->Option<View>{
 if b.len()!=31||&take::<4>(&mut b)?!=b"MBV1"{return None}
 let nonce=u64::from_le_bytes(take(&mut b)?);let seq=u32::from_le_bytes(take(&mut b)?);let[open,valid,overflow]=take::<3>(&mut b)?;
 let power=i32::from_le_bytes(take(&mut b)?);let player=i32::from_le_bytes(take(&mut b)?);let effect=i32::from_le_bytes(take(&mut b)?);
 if nonce==0||open>1||valid>1||overflow>1||!(0..=MAX).contains(&power)||!(0..=500).contains(&player)||!(-1..=4).contains(&effect){return None}
 Some(View{nonce,seq,open:open!=0,valid:valid!=0,power,player,effect,overflow:overflow!=0})
}
fn request_bytes(q:Request)->Vec<u8>{let mut b=b"MBA1".to_vec();b.extend(q.nonce.to_le_bytes());b.extend(q.seq.to_le_bytes());b.push(q.op);b}
fn request_decode(mut b:&[u8])->Option<Request>{
 if b.len()!=17||&take::<4>(&mut b)?!=b"MBA1"{return None}let nonce=u64::from_le_bytes(take(&mut b)?);let seq=u32::from_le_bytes(take(&mut b)?);let op=take::<1>(&mut b)?[0];(nonce!=0&&op<=8).then_some(Request{nonce,seq,op})
}
fn send(h:&mut dyn ServerHost,p:PlayerRef,v:View)->bool{let token=lock(&OPEN).clone();token.is_some_and(|t|t.send(h,p,&encode(v)).is_ok())}
fn allowed(h:&dyn Host,p:PlayerRef,pos:[i32;3])->bool{
 p.is_fake(h)==Some(false)&&p.is_spectator(h)==Some(false)&&p.entity().is_alive(h)==Some(true)&&p.entity().position(h).is_some_and(|a|(0..3).map(|i|(a[i]-f64::from(pos[i])-0.5).powi(2)).sum::<f64>()<=64.)
}
fn view(st:State,player:i32,nonce:u64,seq:u32,open:bool)->View{View{nonce,seq,open,valid:true,power:st.power,player,effect:st.effect,overflow:st.overflow}}
pub fn open(h:&mut dyn ServerHost,p:PlayerRef,pos:[i32;3])->bool{
 if !allowed(h,p,pos){return false}let Some(l)=p.level(h)else{return false};let Some(st)=maid_beacon::load(h,l,pos)else{return false};let(Some(dim),Some(now))=(l.dimension().id(h),l.game_time(h))else{return false};
 let nonce=NEXT.fetch_add(1,Ordering::Relaxed).max(1);let mut v=view(st,super::altar::points(h,p.uuid()),nonce,0,true);
 if !send(h,p,v){return false}v.open=false;put(p.uuid(),Session{pos,dim,instance:st.instance,view:v,last:now});true
}
fn action(raw:Vec<u8>,ctx:&mut dyn IPayloadContext)->Result<(),String>{
 let Some(q)=request_decode(&raw)else{return Ok(())};let Ok(p)=ctx.player()else{return Ok(())};let Ok(h)=ctx.server_host()else{return Ok(())};
 let Some(mut s)=lock(&SESSIONS).as_mut().and_then(|m|m.remove(&p.uuid()))else{return Ok(())};
 if q.nonce!=s.view.nonce{put(p.uuid(),s);return Ok(())}
 let Some(l)=p.level(h)else{return Ok(())};let Some(now)=l.game_time(h)else{return Ok(())};
 let st=maid_beacon::load(h,l,s.pos);
 if !allowed(h,p,s.pos)||l.dimension().id(h).as_deref()!=Some(s.dim.as_str())||now<s.last||now.saturating_sub(s.last)>1200||st.is_none_or(|v|v.instance!=s.instance){
  s.view.valid=false;s.view.open=false;let _=send(h,p,s.view);return Ok(())
 }
 if q.seq!=s.view.seq||now.saturating_sub(s.last)<2&&s.view.seq!=0{if now.saturating_sub(s.last)>=5{let _=send(h,p,s.view);}put(p.uuid(),s);return Ok(())}
 let st=if q.op==8{st}else{maid_beacon::apply(h,l,s.pos,p,s.instance,q.op)};
 let Some(st)=st else{return Ok(())};
 s.view=view(st,super::altar::points(h,p.uuid()),q.nonce,q.seq.wrapping_add(1),false);s.last=now;
 let _=send(h,p,s.view);put(p.uuid(),s);Ok(())
}
fn receive(raw:Vec<u8>,ctx:&mut dyn IPayloadContext)->Result<(),String>{
 let Some(v)=decode(&raw)else{return Ok(())};let Ok(h)=ctx.client_host()else{return Ok(())};let active=active(h);let mut c=lock(&CLIENT);
 if v.open&&v.valid{c.pending=Some(v);c.request=None;c.wait=0;}
 else if active&&c.view.is_some_and(|x|x.nonce==v.nonce&&x.seq<=v.seq){c.view=Some(v);c.request=None;c.wait=0;}
 Ok(())
}
pub fn register(r:&mut dyn Registrar){
 *lock(&OPEN)=Some(r.payload_handlers().registrar("1").optional().play_to_client_typed::<Vec<u8>>(PayloadId("touhou_little_maid:maid_beacon_view".into()),receive));
 *lock(&ACTION)=Some(r.payload_handlers().registrar("1").optional().play_to_server_typed::<Vec<u8>>(PayloadId("touhou_little_maid:maid_beacon_action".into()),action));
}
pub fn active(h:&dyn ClientHost)->bool{h.mod_screen()==Some(SCREEN)}
pub fn tick(h:&mut dyn ClientHost){
 let pending=lock(&CLIENT).pending.take();if let Some(v)=pending{if active(h)||h.mod_screen_open(SCREEN){let mut c=lock(&CLIENT);c.view=Some(v);c.request=None;c.wait=0;c.ticks=0;}}
 if !active(h){reset_client();return}
 let q={let mut c=lock(&CLIENT);c.ticks=c.ticks.wrapping_add(1);if c.wait>0{c.wait-=1;}
  let mut q=c.request.take();if q.is_none()&&c.wait==0&&c.ticks%20==0{if let Some(v)=c.view.filter(|v|v.valid){q=Some(Request{nonce:v.nonce,seq:v.seq,op:8});c.wait=40;}}q};
 if let Some(q)=q{let token=lock(&ACTION).clone();if !token.is_some_and(|t|t.send(h,&request_bytes(q)).is_ok()){lock(&CLIENT).wait=0;}}
}
#[derive(Clone,Copy)]
struct Layout{o:[f32;2],s:f32}
impl Layout{
 fn new(size:[f32;2])->Self{let s=((size[0]-8.)/300.).min((size[1]-8.)/115.).clamp(0.1,1.);Self{o:[(size[0]-300.*s)*0.5,(size[1]-113.*s)*0.5],s}}
 fn rect(self,r:[f32;4])->[f32;4]{[self.o[0]+r[0]*self.s,self.o[1]+r[1]*self.s,r[2]*self.s,r[3]*self.s]}
 fn hit(self,m:[f32;2],r:[f32;4])->bool{let[x,y,w,h]=self.rect(r);m[0]>=x&&m[0]<x+w&&m[1]>=y&&m[1]<y+h}
}
fn effect_button(i:usize)->[f32;4]{[146.+i as f32*26.,19.,22.,22.]}
const ADD:[f32;4]=[118.,72.,76.,20.];const TAKE:[f32;4]=[196.,72.,76.,20.];const OVERFLOW:[f32;4]=[118.,94.,154.,20.];
fn loc(h:&dyn ClientHost,k:&str,fallback:&str)->String{h.translate(k).unwrap_or_else(||fallback.into())}
fn text(d:&mut dyn DrawContext,l:Layout,p:[f32;2],s:&str,c:u32){let r=l.rect([p[0],p[1],0.,0.]);d.text_scaled(s,[r[0],r[1]],c,false,l.s);}
fn center(d:&mut dyn DrawContext,l:Layout,r:[f32;4],s:&str,c:u32){let w=d.text_width(s);text(d,l,[r[0]+(r[2]-w)*0.5,r[1]+(r[3]-8.)*0.5],s,c)}
fn blit(d:&mut dyn DrawContext,l:Layout,src:[f32;4],dst:[f32;4]){let _=d.sprite(BG,src,l.rect(dst),None);}
fn button(d:&mut dyn DrawContext,l:Layout,r:[f32;4],s:&str,enabled:bool,hover:bool){d.gui_nine_slice(if !enabled{"widget/button_disabled"}else if hover{"widget/button_highlighted"}else{"widget/button"},l.rect(r),0xffffffff);center(d,l,r,s,if enabled{0xffffffff}else{0xffaaaaaa});}
pub fn draw(h:&dyn ClientHost,e:&mut ScreenRenderPostEvent<'_>){
 if !active(h){return}let (v,busy)={let c=lock(&CLIENT);(c.view,c.wait>0)};let Some(v)=v else{return};
 let d=&mut *e.draw;let size=d.size();let l=Layout::new(size);let mouse=e.screen.mouse;d.blur_behind();d.fill([0.,0.,size[0],size[1]],0x70000000);
 blit(d,l,[0.,0.,142.,111.],[0.,2.,142.,111.]);blit(d,l,[44.,111.,154.,15.],[118.,1.,154.,15.]);
 if !v.valid{center(d,l,[118.,24.,154.,40.],&loc(h,"nclr.touhou_little_maid.beacon_unavailable","Beacon unavailable"),0xffff5555);return}
 for i in 0..5{
  let r=effect_button(i);let selected=v.effect==i as i32;let hover=l.hit(mouse,r);blit(d,l,[if selected{22.}else{0.},if hover{133.}else{111.},22.,22.],r);
  if !d.sprite(&format!("mob_effect/{}",NAMES[i]),[0.,0.,18.,18.],l.rect([r[0]+2.,r[1]+2.,18.,18.]),None){center(d,l,r,&format!("{}",i+1),0xffffffff);}
 }
 for(src,dst)in [([44.,126.,12.,12.],[224.,44.,12.,12.]),([44.,138.,12.,12.],[224.,58.,12.,12.]),([58.,128.,74.,9.],[146.,46.,74.,9.]),([58.,128.,74.,9.],[146.,59.,74.,9.])]{blit(d,l,src,dst);}
 let lamp=74.*v.power as f32/MAX as f32;let player=74.*v.player as f32/500.;
 if lamp>0.{blit(d,l,[58.,138.,lamp,5.],[146.,48.,lamp,5.]);}if player>0.{blit(d,l,[58.,143.,player,5.],[146.,61.,player,5.]);}
 text(d,l,[240.,46.],&format!("{:.2}",v.power as f64/1000.),0xffffffff);text(d,l,[240.,60.],&format!("{:.2}",v.player as f64/100.),0xffffffff);
 let cost=loc(h,"gui.touhou_little_maid.maid_beacon.cost_power","Cost per hour: %s P").replace("%s",if v.effect<0{"0.00"}else{"0.90"});
 center(d,l,[118.,1.,154.,15.],&cost,if v.effect<0{0xff555555}else{0xffffffff});
 for(r,label)in [(ADD,loc(h,"gui.touhou_little_maid.maid_beacon.add_one","Store 1 P")),(TAKE,loc(h,"gui.touhou_little_maid.maid_beacon.min_one","Take 1 P")),(OVERFLOW,loc(h,if v.overflow{"gui.touhou_little_maid.maid_beacon.overflow_delete_true"}else{"gui.touhou_little_maid.maid_beacon.overflow_delete_false"},if v.overflow{"Discard overflow: on"}else{"Discard overflow: off"}))]{button(d,l,r,&label,!busy,l.hit(mouse,r));}
 for i in 0..5{if l.hit(mouse,effect_button(i)){let _=d.gui_tooltip(&[Text::translate(&format!("effect.minecraft.{}",NAMES[i]),vec![])],mouse);}}
}
fn hit(l:Layout,m:[f32;2])->Option<u8>{for i in 0..5{if l.hit(m,effect_button(i)){return Some(i as u8)}}if l.hit(m,ADD){Some(5)}else if l.hit(m,TAKE){Some(6)}else if l.hit(m,OVERFLOW){Some(7)}else{None}}
pub fn press(h:&dyn ClientHost,e:&mut ScreenMouseButtonPressedPreEvent<'_>)->Flow{
 if !active(h){return Flow::Continue}let mut c=lock(&CLIENT);
 if e.button==0&&c.wait==0&&let Some(v)=c.view.filter(|v|v.valid)&&let Some(op)=hit(Layout::new([e.screen.rect[2],e.screen.rect[3]]),e.screen.mouse){c.request=Some(Request{nonce:v.nonce,seq:v.seq,op});c.wait=40}
 Flow::Cancel
}
#[test]fn wire_and_layout(){let v=View{nonce:3,seq:5,open:true,valid:true,power:550,player:43,effect:2,overflow:true};let b=encode(v);assert_eq!(decode(&b),Some(v));for n in 0..b.len(){assert!(decode(&b[..n]).is_none())}assert!(decode(&encode(View{power:MAX+1,..v})).is_none());let q=Request{nonce:3,seq:5,op:8};assert_eq!(request_decode(&request_bytes(q)),Some(q));assert!(request_decode(&request_bytes(Request{op:9,..q})).is_none());let l=Layout::new([300.,115.]);for i in 0..5{let r=l.rect(effect_button(i));assert_eq!(hit(l,[r[0]+1.,r[1]+1.]),Some(i as u8));}}
