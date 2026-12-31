//! Original fox-scroll screen (400x208, dimension tabs and five targets)
//! over the native mod screen. Network packets are bounded and requests
//! select a server-issued row, never client-provided coordinates.
use mod_api::*;
use std::{collections::{BTreeSet,HashMap},sync::{Mutex,atomic::{AtomicU64,Ordering}}};
use super::fox_scroll::{Kind,Record,Key};
const SCREEN:&str="touhou_little_maid:fox_scroll";
const PER_PAGE:usize=5;
const DIM_PAGE:usize=8;
const MAX_PACKET:usize=4096;
const MAX_SESSIONS:usize=64;
const TTL:i64=12000;
const MAGIC:&[u8;4]=b"FSU1";
static NONCE:AtomicU64=AtomicU64::new(1);
static SESSIONS:Mutex<Option<HashMap<u128,Session>>>=Mutex::new(None);
static OPEN:Mutex<Option<ToClient<Vec<u8>>>>=Mutex::new(None);
static REQUEST:Mutex<Option<ToServer<Vec<u8>>>>=Mutex::new(None);
#[derive(Clone,Debug,PartialEq,Eq)]
struct Row{name:String,pos:[i32;3]}
#[derive(Clone,Debug,PartialEq,Eq)]
struct View{nonce:u64,seq:u32,kind:Kind,open:bool,saved:bool,dim_page:u16,dim_pages:u16,page:u16,pages:u16,selected:String,dims:Vec<String>,rows:Vec<Row>}
struct Session{view:View,visible:Vec<Key>,held:ItemStack,origin:String,last:i64,last_reply:i64}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Request{nonce:u64,seq:u32,op:u8,index:u8}
#[derive(Default)]
struct Client{active:Option<View>,pending:Option<View>,action:Option<Request>,wait:u32}
static CLIENT:Mutex<Client>=Mutex::new(Client{active:None,pending:None,action:None,wait:0});
fn lock<T>(m:&Mutex<T>)->std::sync::MutexGuard<'_,T>{m.lock().unwrap_or_else(|e|e.into_inner())}
pub fn reset_server(){*lock(&SESSIONS)=None;}
pub fn reset_client(){*lock(&CLIENT)=Client::default();}
fn string(v:&mut Vec<u8>,s:&str){v.extend((s.len()as u16).to_le_bytes());v.extend(s.as_bytes());}
fn take<const N:usize>(b:&mut &[u8])->Option<[u8;N]>{let(a,r)=b.split_at_checked(N)?;*b=r;a.try_into().ok()}
fn read_string(b:&mut &[u8],max:usize)->Option<String>{let n=u16::from_le_bytes(take(b)?)as usize;if n>max{return None}let(a,r)=b.split_at_checked(n)?;*b=r;let s=String::from_utf8(a.to_vec()).ok()?;(!s.chars().any(|c|c.is_control()||c=='\u{a7}')).then_some(s)}
fn dim_ok(s:&str)->bool{!s.is_empty()&&s.len()<=128&&Identifier::parse_namespaced(s).is_some()}
fn encode(v:&View)->Vec<u8>{
 let mut b=Vec::new();b.extend(MAGIC);b.extend(v.nonce.to_le_bytes());b.extend(v.seq.to_le_bytes());b.extend([v.kind.byte(),v.open as u8,v.saved as u8]);
 for n in [v.dim_page,v.dim_pages,v.page,v.pages]{b.extend(n.to_le_bytes())}string(&mut b,&v.selected);
 b.push(v.dims.len()as u8);for s in &v.dims{string(&mut b,s)}
 b.push(v.rows.len()as u8);for r in &v.rows{string(&mut b,&r.name);for n in r.pos{b.extend(n.to_le_bytes())}}
 b
}
fn decode(mut b:&[u8])->Option<View>{
 if b.len()>MAX_PACKET||&take::<4>(&mut b)?!=MAGIC{return None}let nonce=u64::from_le_bytes(take(&mut b)?);let seq=u32::from_le_bytes(take(&mut b)?);
 let [k,open,saved]=take::<3>(&mut b)?;let kind=Kind::from_byte(k)?;
 let dim_page=u16::from_le_bytes(take(&mut b)?);let dim_pages=u16::from_le_bytes(take(&mut b)?);let page=u16::from_le_bytes(take(&mut b)?);let pages=u16::from_le_bytes(take(&mut b)?);
 if nonce==0||open>1||saved>1||dim_pages==0||dim_pages>512||dim_page>=dim_pages||pages==0||pages>820||page>=pages{return None}
 let selected=read_string(&mut b,128)?;
 let n=take::<1>(&mut b)?[0]as usize;if n>DIM_PAGE{return None}
 let mut dims=Vec::with_capacity(n);for _ in 0..n{let s=read_string(&mut b,128)?;if !dim_ok(&s)||dims.contains(&s){return None}dims.push(s)}
 let n=take::<1>(&mut b)?[0]as usize;if n>PER_PAGE{return None}
 let mut rows=Vec::with_capacity(n);for _ in 0..n{let name=read_string(&mut b,256)?;let pos=[i32::from_le_bytes(take(&mut b)?),i32::from_le_bytes(take(&mut b)?),i32::from_le_bytes(take(&mut b)?)];rows.push(Row{name,pos})}
 if !b.is_empty()||(!selected.is_empty()&&!dim_ok(&selected))||(selected.is_empty()&&!rows.is_empty()){return None}
 Some(View{nonce,seq,kind,open:open!=0,saved:saved!=0,dim_page,dim_pages,page,pages,selected,dims,rows})
}
fn request_bytes(r:Request)->Vec<u8>{let mut b=Vec::new();b.extend(MAGIC);b.extend(r.nonce.to_le_bytes());b.extend(r.seq.to_le_bytes());b.extend([r.op,r.index]);b}
fn request_decode(mut b:&[u8])->Option<Request>{
 if b.len()!=18||&take::<4>(&mut b)?!=MAGIC{return None}let nonce=u64::from_le_bytes(take(&mut b)?);let seq=u32::from_le_bytes(take(&mut b)?);let[op,index]=take::<2>(&mut b)?;
 (nonce!=0&&op<=5&&match op{2=>index<DIM_PAGE as u8,5=>index<PER_PAGE as u8,_=>index==0}).then_some(Request{nonce,seq,op,index})
}
fn rebuild(v:&mut View,rows:&[(Key,Record)])->Vec<Key>{
 let dimensions:BTreeSet<_>=rows.iter().map(|(_,r)|r.dim.clone()).collect();let dims:Vec<_>=dimensions.into_iter().collect();
 v.dim_pages=dims.len().div_ceil(DIM_PAGE).max(1)as u16;v.dim_page=v.dim_page.min(v.dim_pages-1);
 v.dims=dims.iter().skip(v.dim_page as usize*DIM_PAGE).take(DIM_PAGE).cloned().collect();
 if !dims.contains(&v.selected){v.selected=dims.first().cloned().unwrap_or_default();v.page=0;}
 let matching:Vec<_>=rows.iter().filter(|(_,r)|r.dim==v.selected).collect();
 v.pages=matching.len().div_ceil(PER_PAGE).max(1)as u16;v.page=v.page.min(v.pages-1);
 let mut visible=Vec::new();v.rows.clear();
 for (id,r) in matching.into_iter().skip(v.page as usize*PER_PAGE).take(PER_PAGE){visible.push(*id);v.rows.push(Row{name:r.name.clone(),pos:r.pos});}
 visible
}
fn at(h:&dyn Host,p:PlayerRef)->Option<(String,i64)>{let l=p.level(h)?;Some((l.dimension().id(h)?,l.game_time(h)?))}
fn hand(h:&mut dyn ServerHost,p:PlayerRef)->Option<ItemStack>{ItemPlace::PlayerHand{player:p.uuid(),hand:Hand::Main}.stack(h)}
fn live(h:&dyn ServerHost,p:PlayerRef)->bool{p.is_fake(h)==Some(false)&&p.is_spectator(h)==Some(false)&&p.entity().is_alive(h)==Some(true)}
fn send(h:&mut dyn ServerHost,p:PlayerRef,v:&View)->bool{let b=encode(v);if b.len()>MAX_PACKET{return false}let token=lock(&OPEN).clone();token.is_some_and(|t|t.send(h,p,&b).is_ok())}
fn insert_session(owner:u128,s:Session){
 let mut all=lock(&SESSIONS);let m=all.get_or_insert_with(HashMap::new);
 if m.len()>=MAX_SESSIONS&&!m.contains_key(&owner){if let Some(old)=m.iter().min_by_key(|(_,x)|x.last).map(|(k,_)|*k){m.remove(&old);}}
 m.insert(owner,s);
}
pub fn forget_player(uuid:u128){if let Some(m)=lock(&SESSIONS).as_mut(){m.remove(&uuid);}}
pub fn open(h:&mut dyn ServerHost,p:PlayerRef,kind:Kind,stack:&ItemStack,rows:&[(Key,Record)])->bool{
 if !live(h,p)||stack.count()!=1||hand(h,p).as_ref()!=Some(stack){return false}
 let Some((origin,last))=at(h,p)else{return false};
 let nonce=NONCE.fetch_add(1,Ordering::Relaxed).max(1);
 let mut v=View{nonce,seq:0,kind,open:true,saved:false,dim_page:0,dim_pages:1,page:0,pages:1,selected:String::new(),dims:vec![],rows:vec![]};
 let visible=rebuild(&mut v,rows);
 if !send(h,p,&v){forget_player(p.uuid());return false}
 v.open=false;insert_session(p.uuid(),Session{view:v,visible,held:stack.clone(),origin,last,last_reply:last});true
}
fn resolve_target<'a>(rows:&'a[(Key,Record)],visible:&[Key],kind:Kind,owner:u128,index:u8)->Option<&'a Record>{
 let target=visible.get(index as usize)?;
 if target.0!=kind{return None}
 rows.iter().find(|(id,r)|id==target&&r.owner==owner).map(|(_,r)|r)
}
fn session_valid(s:&Session,origin:&str,now:i64,held:&ItemStack)->bool{
 s.origin==origin&&now>=s.last&&now.saturating_sub(s.last)<=TTL&&s.held==*held&&held.count()==1
}
fn track_tag(h:&dyn Host,stack:&ItemStack,dim:&str,pos:[i32;3])->Option<ItemStack>{
 if !dim_ok(dim){return None}
 let mut s=stack.clone();
 let mut patch=s.components().map(|p|p.as_nbt().clone()).unwrap_or_default();
 let mut custom=match ItemResource::of(&s).value(h,&ComponentId::new("minecraft:custom_data")?){Some(Tag::Compound(d))=>d,_=>Compound::new()};
 let position:Compound=[("X".into(),Tag::Int(pos[0])),("Y".into(),Tag::Int(pos[1])),("Z".into(),Tag::Int(pos[2]))].into();
 let info:Compound=[("Dimension".into(),Tag::String(dim.into())),("Position".into(),Tag::Compound(position))].into();
 custom.insert("TrackInfo".into(),Tag::Compound(info));patch.insert("minecraft:custom_data".into(),Tag::Compound(custom));
 s.set_components(patch).ok()?;Some(s)
}
fn track_info(h:&dyn Host,stack:&ItemStack)->Option<(String,[i32;3])>{
 let Tag::Compound(custom)=ItemResource::of(stack).value(h,&ComponentId::new("minecraft:custom_data")?)? else{return None};
 let Tag::Compound(info)=custom.get(&"TrackInfo".into())? else{return None};
 let dim=super::maid_items::str_tag(info,"Dimension")?;if !dim_ok(&dim){return None}
 let Tag::Compound(pos)=info.get(&"Position".into())? else{return None};
 Some((dim,[super::maid_items::int_tag(pos,"X")?,super::maid_items::int_tag(pos,"Y")?,super::maid_items::int_tag(pos,"Z")?]))
}
fn save(h:&mut dyn ServerHost,p:PlayerRef,old:&ItemStack,row:&Record)->Option<ItemStack>{
 let new=track_tag(h,old,&row.dim,row.pos)?;
 let place=ItemPlace::Strict(Box::new(ItemPlace::PlayerHand{player:p.uuid(),hand:Hand::Main}));
 h.transaction(|host,tx|{
  if place.stack(host).as_ref()!=Some(old)||place.extract(host,tx,&ItemResource::of(old),1)!=1||place.insert(host,tx,&ItemResource::of(&new),1)!=1{return Err(())}Ok(())
 }).ok()?;Some(new)
}
fn handle_request(raw:Vec<u8>,ctx:&mut dyn IPayloadContext)->Result<(),String>{
 let Some(q)=request_decode(&raw)else{return Ok(())};let Ok(p)=ctx.player()else{return Ok(())};let Ok(h)=ctx.server_host()else{return Ok(())};
 if !live(h,p){forget_player(p.uuid());return Ok(())}
 let Some(held)=hand(h,p)else{forget_player(p.uuid());return Ok(())};let Some((dim,now))=at(h,p)else{return Ok(())};
 // Remove the session during handling, not holding the global lock through host calls.
 let Some(mut s)=lock(&SESSIONS).as_mut().and_then(|m|m.remove(&p.uuid()))else{return Ok(())};
 if s.view.nonce!=q.nonce{insert_session(p.uuid(),s);return Ok(())}
 if !session_valid(&s,&dim,now,&held)||Kind::from_item(&held.item().id(h))!=Some(s.view.kind){return Ok(())}
 if q.seq!=s.view.seq{
  // A lost response can be recovered by the old sequence, bounded to 4/s.
  if q.seq<s.view.seq&&now.saturating_sub(s.last_reply)>=5{let _=send(h,p,&s.view);s.last_reply=now;}
  insert_session(p.uuid(),s);return Ok(())
 }
 if s.view.seq!=0&&now.saturating_sub(s.last)<2{insert_session(p.uuid(),s);return Ok(())}
 let Some(rows)=super::fox_scroll::owned(h,p.uuid(),s.view.kind)else{return Ok(())};
 s.view.saved=false;
 match q.op{
  0=>s.view.dim_page=s.view.dim_page.saturating_sub(1),
  1=>s.view.dim_page=(s.view.dim_page+1).min(s.view.dim_pages-1),
  2=>if let Some(d)=s.view.dims.get(q.index as usize){s.view.selected=d.clone();s.view.page=0;},
  3=>s.view.page=s.view.page.saturating_sub(1),
  4=>s.view.page=(s.view.page+1).min(s.view.pages-1),
  5=>{
   // Recheck a real owned record of the original kind; never trust supplied coordinates.
   if let Some(r)=resolve_target(&rows,&s.visible,s.view.kind,p.uuid(),q.index){
    if let Some(new)=save(h,p,&held,r){s.held=new;s.view.saved=true;let _=p.action_bar(h,super::ui("fox_scroll_saved"));}
   }
  }
  _=>return Ok(())
 }
 s.view.seq=s.view.seq.wrapping_add(1);s.last=now;s.last_reply=now;
 s.visible=rebuild(&mut s.view,&rows);let _=send(h,p,&s.view);insert_session(p.uuid(),s);Ok(())
}
fn receive(raw:Vec<u8>,ctx:&mut dyn IPayloadContext)->Result<(),String>{
 let Some(v)=decode(&raw)else{return Ok(())};let Ok(h)=ctx.client_host()else{return Ok(())};
 let active=h.mod_screen()==Some(SCREEN);let mut c=lock(&CLIENT);
 if v.open{c.pending=Some(v);c.action=None;c.wait=0}
 else if active&&c.active.as_ref().is_some_and(|a|a.nonce==v.nonce&&v.seq>=a.seq){c.active=Some(v);c.action=None;c.wait=0;}
 Ok(())
}
pub fn register(r:&mut dyn Registrar){
 let open=r.payload_handlers().registrar("1").optional().play_to_client_typed::<Vec<u8>>(PayloadId("touhou_little_maid:fox_scroll_view".into()),receive);
 let request=r.payload_handlers().registrar("1").optional().play_to_server_typed::<Vec<u8>>(PayloadId("touhou_little_maid:fox_scroll_action".into()),handle_request);
 *lock(&OPEN)=Some(open);*lock(&REQUEST)=Some(request);
}
pub fn active(h:&dyn ClientHost)->bool{h.mod_screen()==Some(SCREEN)}
pub fn tick(h:&mut dyn ClientHost){
 let pending=lock(&CLIENT).pending.take();
 if let Some(v)=pending{
  let holding=h.local_player().and_then(|p|h.living(p.entity())).and_then(|e|e.equipment(h,EquipmentSlot::MainHand)).and_then(|s|Kind::from_item(&s.item().id(h)))==Some(v.kind);
  if holding&&(active(h)||h.mod_screen_open(SCREEN)){let mut c=lock(&CLIENT);c.active=Some(v);c.wait=0;c.action=None;}
 }
 if !active(h){reset_client();return}
 let action={let mut c=lock(&CLIENT);if c.wait>0{c.wait-=1;}c.action.take()};
 if let Some(q)=action{let token=lock(&REQUEST).clone();if !token.is_some_and(|t|t.send(h,&request_bytes(q)).is_ok()){lock(&CLIENT).wait=0;}}
}
#[derive(Clone,Copy)]
struct Layout{o:[f32;2],s:f32}
impl Layout{
 fn new(size:[f32;2])->Self{let s=((size[0]-8.)/400.).min((size[1]-8.)/208.).clamp(0.1,1.);Self{o:[(size[0]-400.*s)*0.5,(size[1]-208.*s)*0.5],s}}
 fn rect(self,r:[f32;4])->[f32;4]{[self.o[0]+r[0]*self.s,self.o[1]+r[1]*self.s,r[2]*self.s,r[3]*self.s]}
 fn hit(self,m:[f32;2],r:[f32;4])->bool{let [x,y,w,h]=self.rect(r);m[0]>=x&&m[0]<x+w&&m[1]>=y&&m[1]<y+h}
}
const DIM_PREV:[f32;4]=[0.,170.,26.,19.];const DIM_NEXT:[f32;4]=[124.,170.,26.,19.];
const PREV:[f32;4]=[380.,0.,20.,20.];const NEXT:[f32;4]=[380.,188.,20.,20.];
fn dim_button(i:usize)->[f32;4]{[0.,i as f32*21.,150.,19.]}
fn target_button(i:usize)->[f32;4]{[310.,i as f32*42.+11.,60.,20.]}
fn loc(h:&dyn ClientHost,k:&str,fallback:&str)->String{h.translate(k).unwrap_or_else(||fallback.into())}
fn formatted(h:&dyn ClientHost,k:&str,fallback:&str,value:&str)->String{
 let s=loc(h,k,fallback);s.replace("%1$s",value).replace("%1$d",value).replace("%s",value).replace("%d",value)
}
fn label(d:&mut dyn DrawContext,l:Layout,r:[f32;4],s:&str,color:u32,center:bool){
 let mut text=s.to_string();
 if d.text_width(&text)>r[2]{while !text.is_empty()&&d.text_width(&format!("{text}…"))>r[2]{text.pop();}text.push('…');}
 let x=if center{r[0]+(r[2]-d.text_width(&text))*0.5}else{r[0]};
 let p=l.rect([x,r[1],0.,0.]);d.text_scaled(&text,[p[0],p[1]],color,false,l.s);
}
fn button(d:&mut dyn DrawContext,l:Layout,r:[f32;4],s:&str,selected:bool,enabled:bool,mouse:[f32;2]){
 d.fill(l.rect(r),if !enabled{0xff303030}else if selected{0xff1e90ff}else{0xff434242});
 if enabled&&l.hit(mouse,r){let[x,y,w,h]=r;for b in [[x,y,w,1.],[x,y+h-1.,w,1.],[x,y+1.,1.,h-2.],[x+w-1.,y+1.,1.,h-2.]]{d.fill(l.rect(b),0xfff3efe0)}}
 label(d,l,[r[0]+2.,r[1]+(r[3]-8.)*0.5,r[2]-4.,8.],s,if enabled{0xfff3efe0}else{0xff888888},true);
}
fn pos_text(p:[i32;3])->String{format!("{}, {}, {}",p[0],p[1],p[2])}
pub fn draw(h:&dyn ClientHost,e:&mut ScreenRenderPostEvent<'_>){
 if !active(h){return}let (v,busy)={let c=lock(&CLIENT);(c.active.clone(),c.wait>0)};let Some(v)=v else{return};
 let d=&mut *e.draw;let size=d.size();d.blur_behind();d.fill([0.,0.,size[0],size[1]],0x70000000);let l=Layout::new(size);let mouse=e.screen.mouse;
 if v.selected.is_empty(){label(d,l,[0.,99.,400.,10.],&loc(h,"gui.touhou_little_maid.fox_scroll.empty","No recorded locations"),0xffff3333,true);return}
 for (i,dim) in v.dims.iter().enumerate(){button(d,l,dim_button(i),dim,dim==&v.selected,!busy,mouse)}
 if v.dim_pages>1{
  button(d,l,DIM_PREV,"<",false,!busy&&v.dim_page>0,mouse);button(d,l,DIM_NEXT,">",false,!busy&&v.dim_page+1<v.dim_pages,mouse);
  label(d,l,[30.,175.,90.,10.],&format!("{}/{}",v.dim_page+1,v.dim_pages),0xffaaaaaa,true);
 }
 let current=h.local_player().and_then(|p|p.level(h)).and_then(|l|l.dimension().id(h));
 let player=h.local_player().and_then(|p|p.entity().block_position(h));
 for (i,r) in v.rows.iter().enumerate(){
  let y=i as f32*42.;d.fill(l.rect([152.,y,226.,40.]),0xef58626b);
  label(d,l,[160.,y+4.,144.,8.],&r.name,0xffffaa00,false);
  label(d,l,[160.,y+16.,144.,8.],&formatted(h,"gui.touhou_little_maid.fox_scroll.position","Pos: [%s]",&pos_text(r.pos)),0xffaaaaaa,false);
  let distance=if current.as_deref()==Some(v.selected.as_str()){player.map(|p|{let n=(0..3).map(|i|(f64::from(p[i])-f64::from(r.pos[i])).powi(2)).sum::<f64>().sqrt().floor()as u64;formatted(h,"gui.touhou_little_maid.fox_scroll.distance.same_dimension","Distance: %dm",&n.to_string())})}else{None};
  label(d,l,[160.,y+28.,144.,8.],&distance.unwrap_or_else(||loc(h,"gui.touhou_little_maid.fox_scroll.distance.different_dimension","Distance: ???m")),0xffaaaaaa,false);
  button(d,l,target_button(i),&loc(h,"gui.touhou_little_maid.fox_scroll.track","Track"),false,!busy,mouse);
 }
 if v.pages>1{
  button(d,l,PREV,"^",false,!busy&&v.page>0,mouse);button(d,l,NEXT,"v",false,!busy&&v.page+1<v.pages,mouse);
  label(d,l,[380.,99.,20.,10.],&format!("{}/{}",v.page+1,v.pages),0xffaaaaaa,true);
 }
 if v.saved{label(d,l,[0.,193.,150.,10.],&loc(h,"nclr.touhou_little_maid.fox_scroll_saved","Location recorded"),0xff55ff55,true);}
}
fn hit(v:&View,l:Layout,m:[f32;2])->Option<(u8,u8)>{
 if v.dim_pages>1&&l.hit(m,DIM_PREV)&&v.dim_page>0{return Some((0,0))}
 if v.dim_pages>1&&l.hit(m,DIM_NEXT)&&v.dim_page+1<v.dim_pages{return Some((1,0))}
 for i in 0..v.dims.len(){if l.hit(m,dim_button(i)){return Some((2,i as u8))}}
 if v.pages>1&&l.hit(m,PREV)&&v.page>0{return Some((3,0))}
 if v.pages>1&&l.hit(m,NEXT)&&v.page+1<v.pages{return Some((4,0))}
 for i in 0..v.rows.len(){if l.hit(m,target_button(i)){return Some((5,i as u8))}}
 None
}
pub fn press(h:&dyn ClientHost,e:&mut ScreenMouseButtonPressedPreEvent<'_>)->Flow{
 if !active(h){return Flow::Continue}let mut c=lock(&CLIENT);
 if e.button==0&&c.wait==0&&let Some(v)=c.active.as_ref()&&let Some((op,index))=hit(v,Layout::new([e.screen.rect[2],e.screen.rect[3]]),e.screen.mouse){
  c.action=Some(Request{nonce:v.nonce,seq:v.seq,op,index});c.wait=40;
 }Flow::Cancel
}
pub fn tooltip(h:&dyn ClientHost,s:&ItemStack,lines:&mut Vec<(Text,u32)>){
 let Some(kind)=Kind::from_item(&s.item().id(h))else{return};
 if let Some((dim,pos))=track_info(h,s){
  lines.push((Text::translate("nclr.touhou_little_maid.fox_scroll_tip_dim",vec![Text::literal(dim)]),0xffffaa00));
  lines.push((Text::translate("nclr.touhou_little_maid.fox_scroll_tip_pos",vec![Text::literal(pos_text(pos))]),0xffff5555));
  lines.push((Text::literal(""),0xffffffff));
 }
 lines.push((Text::translate(if kind==Kind::Maid{"tooltips.touhou_little_maid.fox_scroll.red"}else{"tooltips.touhou_little_maid.fox_scroll.white"},vec![]),0xffaaaaaa));
}
#[cfg(test)]
mod tests{
 use super::*;
 fn view()->View{View{nonce:5,seq:0,kind:Kind::Maid,open:true,saved:false,dim_page:0,dim_pages:1,page:0,pages:1,selected:String::new(),dims:vec![],rows:vec![]}}
 fn rows()->Vec<(Key,Record)>{(0..21).map(|i|((Kind::Maid,i+1),Record{owner:1,dim:if i<12{"minecraft:overworld".into()}else{format!("test:d{i:02}")},pos:[i as i32,64,0],name:"酒狐".into(),seen:42})).collect()}
 #[test]fn wire_and_bounds(){let mut v=view();let ids=rebuild(&mut v,&rows());assert_eq!(ids.len(),5);assert_eq!(v.pages,3);assert_eq!(v.dim_pages,2);let b=encode(&v);let wire=encode_payload(&b,MAX_PACKET+16).unwrap();assert_eq!(decode_payload::<Vec<u8>>(&wire).unwrap(),b);assert_eq!(decode(&b),Some(v));for n in 0..b.len(){assert!(decode(&b[..n]).is_none())}let q=Request{nonce:5,seq:0,op:5,index:4};assert_eq!(request_decode(&request_bytes(q)),Some(q));assert!(request_decode(&request_bytes(Request{index:5,..q})).is_none());}
 #[test]fn paged_selection_and_original_rects(){let mut v=view();rebuild(&mut v,&rows());v.page=2;let ids=rebuild(&mut v,&rows());assert_eq!(ids.len(),2);v.dim_page=1;rebuild(&mut v,&rows());assert_eq!(v.dims.len(),2);let l=Layout::new([400.,208.]);let r=l.rect(target_button(1));assert_eq!(hit(&v,l,[r[0]+2.,r[1]+2.]),Some((5,1)));let empty=Layout::new([240.,160.]);assert!(empty.s<1.);}
 #[test]fn owner_kind_and_snapshot_selection(){
  let mut rows=rows();let mut v=view();let keys=rebuild(&mut v,&rows);
  assert_eq!(resolve_target(&rows,&keys,Kind::Maid,1,0).unwrap().pos,[0,64,0]);
  assert!(resolve_target(&rows,&keys,Kind::Grave,1,0).is_none());
  assert!(resolve_target(&rows,&keys,Kind::Maid,2,0).is_none());
  assert!(resolve_target(&rows,&keys,Kind::Maid,1,7).is_none());
  rows[0].1.owner=2;
  assert!(resolve_target(&rows,&keys,Kind::Maid,1,0).is_none());
  rows.remove(0);assert!(resolve_target(&rows,&keys,Kind::Maid,1,0).is_none());
 }
 #[test]fn actual_hand_transaction_preserves_existing_components_and_refuses_changed_scroll(){
  use mod_api::prelude::{ItemsHost,PlayersHost};
  let mut h=mod_api::testing::FakeHost::new();
  let id=Identifier::parse_namespaced("touhou_little_maid:red_fox_scroll").unwrap();
  h.registries.resolve_items([id.clone()]).unwrap();
  let old=super::super::maid_items::tagged(&h,ItemStack::of(h.item_key(&id).unwrap()),[("marker".into(),Tag::Int(42))].into()).unwrap();
  let row=rows().remove(0).1;
  h.join(1,10).slots.insert(0,old.clone());let p=h.player(1).unwrap();
  let s=Session{view:view(),visible:vec![],held:old.clone(),origin:"minecraft:overworld".into(),last:20,last_reply:20};
  assert!(session_valid(&s,"minecraft:overworld",21,&old));assert!(!session_valid(&s,"minecraft:the_end",21,&old));assert!(!session_valid(&s,"minecraft:overworld",12021,&old));
  let new=save(&mut h,p,&old,&row).expect("strict real held-stack replace");
  assert_eq!(new.count(),1);assert_eq!(track_info(&h,&new),Some((row.dim.clone(),row.pos)));
  assert_eq!(super::super::maid_items::int_tag(&super::super::maid_items::sub(&h,&new),"marker"),Some(42));
  assert_eq!(h.players.get(1).unwrap().main_hand(),Some(&new));
  assert!(!session_valid(&s,"minecraft:overworld",21,&new));
  assert!(save(&mut h,p,&old,&row).is_none());assert_eq!(h.players.get(1).unwrap().main_hand(),Some(&new));
  assert!(h.players.get(1).unwrap().given.is_empty());
 }
 #[test]fn invalid_data_refused(){let mut v=view();v.selected="invalid namespace".into();assert!(decode(&encode(&v)).is_none());v.selected.clear();v.rows.push(Row{name:"a".into(),pos:[0;3]});assert!(decode(&encode(&v)).is_none());}
}
