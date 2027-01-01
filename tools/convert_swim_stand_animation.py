from pathlib import Path
import hashlib,json,re,sys
from convert_joy_animations import vector,convert,f,arr
root=Path(sys.argv[1])
doc=root/'assets/touhou_little_maid/docs/winefox_swim_stand_animation_excerpt.json'
source='9ef981ea6fc2f5ddf3da62e993741eabcc75ce25'
if len(sys.argv)>2:
 raw=Path(sys.argv[2]).read_bytes()
 assert hashlib.sha1(b'blob '+str(len(raw)).encode()+b'\0'+raw).hexdigest()==source
 a=json.loads(raw)['animations']
 excerpt={'source':'https://github.com/TartaricAcid/TouhouLittleMaid/tree/8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6','source_blob':source,'license':'CC-BY-NC-SA-4.0','clips':{'swim_stand':a['swim_stand']}}
 doc.write_text(json.dumps(excerpt,ensure_ascii=False,separators=(',',':'))+'\n',encoding='utf8',newline='\n')
data=json.loads(doc.read_text(encoding='utf8'))
assert data['source_blob']==source and data['license']=='CC-BY-NC-SA-4.0'
clip=data['clips']['swim_stand']
assert clip['animation_length']==1.33333 and clip['loop'] is True
bones={n:i for i,n in enumerate(re.findall(r'Bone\{name:"([^"]+)"',(root/'src/anim_data.rs').read_text(encoding='utf8')))}
expr={'AllBody':['math.min(30,(math.sqrt(50*query.ground_speed)))','-ysm.head_yaw*0.5','ysm.head_yaw*0.15'],'MHead':['-math.min(30,(math.sqrt(50*query.ground_speed)))','ysm.head_yaw*0.5',0]}
out=['// Original Wine Fox swim_stand (CC BY-NC-SA 4.0). Generated, never hand-edit.','use super::{Clip,Key,Track};','const TRACKS: &[Track] = &[']
missing=set();count=tracks=0;dynamic=set()
for bone,channels in clip['bones'].items():
 if bone not in bones:missing.add(bone);continue
 for kind,value in channels.items():
  channel={'position':0,'rotation':1,'scale':2}[kind]
  entries=[(0.,value)] if not isinstance(value,dict) else sorted((float(t),v) for t,v in value.items())
  out.append(f'Track{{bone:{bones[bone]},channel:{channel},keys:&[')
  for t,v in entries:
   assert not isinstance(v,dict)
   v=vector(v,channel)
   if any(isinstance(x,str) for x in v):
    assert channel==1 and len(entries)==1 and v==expr[bone]
    dynamic.add(bone);v=[0,0,0]
   v=arr(convert(v,channel))
   out.append(f'Key{{t:{f(t)},pre:{v},post:{v},interp:0}},')
   count+=1
  out.append(']},');tracks+=1
assert count==763 and dynamic==set(expr)
assert missing=={'BackDress','DaiMao','HairDownLeft','HairDownRight','HatRibbon','HatRibbon2','HatRibbon3','LeftArm2','LeftLeg2','LeftLongHair','Ribbon','RightArm2','RightLeg2','RightLongHair'}
out.extend(['];','pub(super) const SWIM_STAND: Clip = Clip{length:1.33333,looping:true,tracks:TRACKS};',f'pub(super) const ALL_BODY:usize={bones["AllBody"]};',f'pub(super) const M_HEAD:usize={bones["MHead"]};'])
(root/'src/swim_stand_anim_data.rs').write_text('\n'.join(out)+'\n',encoding='utf8',newline='\n')
print(tracks,count,sorted(missing),dynamic)
