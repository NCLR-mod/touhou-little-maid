from pathlib import Path
import json,re,sys,hashlib
from convert_joy_animations import vector,convert,f,arr
root=Path(sys.argv[1])
doc=root/'assets/touhou_little_maid/docs/original_jump_animation.json'
source='9ef981ea6fc2f5ddf3da62e993741eabcc75ce25'
if len(sys.argv)>2:
 raw=Path(sys.argv[2]).read_bytes()
 assert hashlib.sha1(b'blob '+str(len(raw)).encode()+b'\0'+raw).hexdigest()==source
 data={'source':'https://github.com/TartaricAcid/TouhouLittleMaid/tree/8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6','source_blob':source,'license':'CC-BY-NC-SA-4.0','clip':json.loads(raw)['animations']['jump']}
 doc.write_text(json.dumps(data,ensure_ascii=False,separators=(',',':'))+'\n',encoding='utf8',newline='\n')
data=json.loads(doc.read_text(encoding='utf8'));assert data['source_blob']==source
clip=data['clip'];assert clip['loop'] is True and clip['animation_length']==0.75
bones={n:i for i,n in enumerate(re.findall(r'Bone\{name:"([^"]+)"',(root/'src/anim_data.rs').read_text(encoding='utf8')))}
out=['// CC BY-NC-SA 4.0 original Wine Fox jump animation. Generated.','use super::{Clip,Key,Track};','const TRACKS:&[Track]=&[']
missing=[];dynamic=[];keys=0;tracks=0
for bone,channels in clip['bones'].items():
 if bone not in bones:missing.append(bone);continue
 for kind,value in channels.items():
  ch={'position':0,'rotation':1,'scale':2}[kind]
  ent=sorted((float(t),v) for t,v in value.items()) if isinstance(value,dict) else [(0.,value)]
  out.append(f'Track{{bone:{bones[bone]},channel:{ch},keys:&['); tracks+=1
  for t,v in ent:
   v=list(vector(v,ch))
   for i,x in enumerate(v):
    if isinstance(x,str):
     assert len(ent)==1 and ch==1
     dynamic.append((bone,i,x));v[i]=0
   a=arr(convert(v,ch));keys+=1
   out.append(f'Key{{t:{f(t)},pre:{a},post:{a},interp:0}},')
  out.append(']},')
assert set(missing)=={'Arm2','RightSideHair','Leg','LeftSideHair','wb','xiao','UpperBody2','Head2'}
expected=[('LeftArm',0,'ysm.has_offhand?30:0'),('LeftArm',2,'-20+(query.vertical_speed/math.abs(query.vertical_speed)*(1-math.exp(-0.1*math.abs(query.vertical_speed)))*30)'),('LeftForeArm',0,'-(query.vertical_speed/math.abs(query.vertical_speed)*(1-math.exp(-0.1*math.abs(query.vertical_speed)))*30)+(ysm.has_offhand?-50:-80)'),('RightArm',0,'ysm.has_mainhand?30:0'),('RightArm',2,'20-(query.vertical_speed/math.abs(query.vertical_speed)*(1-math.exp(-0.1*math.abs(query.vertical_speed)))*30)'),('RightForeArm',0,'-(query.vertical_speed/math.abs(query.vertical_speed)*(1-math.exp(-0.1*math.abs(query.vertical_speed)))*30)+(ysm.has_mainhand?-50:-80)'),('DownBody',0,'-math.clamp(query.ground_speed*4,0,40)'),('AllBody',0,'math.clamp(query.ground_speed*3,0,30)'),('clothe',0,'-7.5-math.clamp(query.ground_speed*3,0,30)')]
assert dynamic==expected,dynamic
out.append('];')
out.append('pub(super) const JUMP:Clip=Clip{length:0.75,looping:true,tracks:TRACKS};')
for n in dict.fromkeys(n for n,_,_ in dynamic):
 out.append(f'pub(super) const {n.upper()}:usize={bones[n]};')
(root/'src/jump_anim_data.rs').write_text('\n'.join(out)+'\n',encoding='utf8',newline='\n')
print(tracks,keys,len(dynamic),missing)
