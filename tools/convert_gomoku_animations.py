"""Convert original winefox static gomoku/win/lost channels for existing rig.
Maintains original missing-bone behavior: no guessed substitute geometry."""
from pathlib import Path
import hashlib,json,re,sys
from convert_joy_animations import vector,convert,f,arr
root=Path(sys.argv[1])
doc=root/'assets/touhou_little_maid/docs/winefox_gomoku_animation_excerpt.json'
source='9ef981ea6fc2f5ddf3da62e993741eabcc75ce25'
names=['gomoku','game_win','game_lost']
if len(sys.argv)>2:
 raw=Path(sys.argv[2]).read_bytes()
 assert hashlib.sha1(b'blob '+str(len(raw)).encode()+b'\0'+raw).hexdigest()==source
 a=json.loads(raw)['animations']
 excerpt={'source':'https://github.com/TartaricAcid/TouhouLittleMaid/tree/8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6','source_blob':source,'license':'CC-BY-NC-SA-4.0','clips':{n:a[n] for n in names}}
 doc.write_text(json.dumps(excerpt,ensure_ascii=False,separators=(',',':'))+'\n',encoding='utf8',newline='\n')
data=json.loads(doc.read_text(encoding='utf8'))
assert data['source_blob']==source and data['license']=='CC-BY-NC-SA-4.0'
bones={n:i for i,n in enumerate(re.findall(r'Bone\{name:"([^"]+)"',(root/'src/anim_data.rs').read_text(encoding='utf8')))}
expected={'gomoku':(57,{'LeftClothe2','RightClothe2','weixiao','AllBody2','Head2','Arm2','wb','Leg'}),'game_win':(7,{'weixiao'}),'game_lost':(8,{'RightEyePublic','LeftEyePublic','kongju','bone17','Ear','Left_ear','Right_ear','weixiao'})}
out=['// Original Wine Fox Gomoku clips (CC BY-NC-SA 4.0). Generated, never hand-edit.','use super::{Clip,Key,Track};']
for name in names:
 clip=data['clips'][name];assert clip['loop'] is True and 'animation_length' not in clip
 count=0;missing=set();n=name.upper();out.append(f'const {n}_TRACKS: &[Track] = &[')
 for bone,channels in clip['bones'].items():
  if bone not in bones:missing.add(bone);continue
  for kind,value in channels.items():
   assert not isinstance(value,dict)
   channel={'position':0,'rotation':1,'scale':2}[kind]
   v=arr(convert(vector(value,channel),channel))
   out.append(f'Track{{bone:{bones[bone]},channel:{channel},keys:&[Key{{t:0.,pre:{v},post:{v},interp:0}}]}},')
   count+=1
 assert (count,missing)==expected[name],(name,count,missing)
 out.extend(['];',f'pub(super) const {n}: Clip = Clip{{length:0.,looping:true,tracks:{n}_TRACKS}};'])
 print(name,count,'missing bones',sorted(missing))
(root/'src/gomoku_anim_data.rs').write_text('\n'.join(out)+'\n',encoding='utf8',newline='\n')
