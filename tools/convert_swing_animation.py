from pathlib import Path
import hashlib,json,re,sys
from convert_joy_animations import vector,convert,f,arr
root=Path(sys.argv[1])
doc=root/'assets/touhou_little_maid/docs/winefox_swing_animation_excerpt.json'
source='9ef981ea6fc2f5ddf3da62e993741eabcc75ce25'
if len(sys.argv)>2:
 raw=Path(sys.argv[2]).read_bytes()
 assert hashlib.sha1(b'blob '+str(len(raw)).encode()+b'\0'+raw).hexdigest()==source
 a=json.loads(raw)['animations']
 excerpt={'source':'https://github.com/TartaricAcid/TouhouLittleMaid/tree/8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6','source_blob':source,'license':'CC-BY-NC-SA-4.0','clips':{'swing_hand':a['swing_hand']}}
 doc.write_text(json.dumps(excerpt,ensure_ascii=False,separators=(',',':'))+'\n',encoding='utf8',newline='\n')
data=json.loads(doc.read_text(encoding='utf8'))
assert data['source_blob']==source and data['license']=='CC-BY-NC-SA-4.0'
clip=data['clips']['swing_hand']
assert clip['animation_length']==0.375 and not clip.get('loop')
bones={n:i for i,n in enumerate(re.findall(r'Bone\{name:"([^"]+)"',(root/'src/anim_data.rs').read_text(encoding='utf8')))}
out=['// Original Wine Fox swing_hand (CC BY-NC-SA 4.0). Generated, never hand-edit.','use super::{Clip,Key,Track};','const SWING_TRACKS: &[Track] = &[']
missing=set();count=0;tracks=0
for bone,channels in clip['bones'].items():
 if bone not in bones:missing.add(bone);continue
 assert bone in {'RightArm','RightForeArm'} and set(channels)=={'rotation'}
 out.append(f'Track{{bone:{bones[bone]},channel:1,keys:&[')
 for time,v in sorted((float(t),v) for t,v in channels['rotation'].items()):
  assert not isinstance(v,dict)
  v=arr(convert(vector(v,1),1))
  out.append(f'Key{{t:{f(time)},pre:{v},post:{v},interp:0}},')
  count+=1
 out.append(']},');tracks+=1
assert missing=={'FOX','AllBody2','Head2','wb'} and tracks==2 and count==14
out.extend(['];','pub(super) const SWING: Clip = Clip{length:0.375,looping:false,tracks:SWING_TRACKS};'])
(root/'src/swing_anim_data.rs').write_text('\n'.join(out)+'\n',encoding='utf8',newline='\n')
print(tracks,count,sorted(missing))
