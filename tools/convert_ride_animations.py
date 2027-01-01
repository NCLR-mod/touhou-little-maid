from pathlib import Path
import hashlib,json,re,sys
from convert_joy_animations import vector,convert,f,arr,SINE
root=Path(sys.argv[1])
doc=root/'assets/touhou_little_maid/docs/original_ride_animations.json'
source={'chair':'9ef981ea6fc2f5ddf3da62e993741eabcc75ce25','boat':'72fbf2a3e175a0f8f3d462eb0e6cd0668ebaf691'}
if len(sys.argv)>2:
 wine,default=(Path(s).read_bytes() for s in sys.argv[2:4])
 for raw,h in [(wine,source['chair']),(default,source['boat'])]:
  assert hashlib.sha1(b'blob '+str(len(raw)).encode()+b'\0'+raw).hexdigest()==h
 wa,da=json.loads(wine)['animations'],json.loads(default)['animations']; assert 'boat' not in wa
 excerpt={'source':'https://github.com/TartaricAcid/TouhouLittleMaid/tree/8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6','source_blobs':source,'license':'CC-BY-NC-SA-4.0','clips':{'chair':wa['chair'],'boat':da['boat']}}
 doc.write_text(json.dumps(excerpt,ensure_ascii=False,separators=(',',':'))+'\n',encoding='utf8',newline='\n')
data=json.loads(doc.read_text(encoding='utf8'))
assert data['source_blobs']==source and data['license']=='CC-BY-NC-SA-4.0'
bones={n:i for i,n in enumerate(re.findall(r'Bone\{name:"([^"]+)"',(root/'src/anim_data.rs').read_text(encoding='utf8')))}
out=['// CC BY-NC-SA 4.0 original Wine Fox chair / default maid boat fallback. Generated.','use super::{Clip,Key,Track,SineTrack};']
for name in ['chair','boat']:
 clip=data['clips'][name]; n=name.upper(); tracks=[];sines=[];missing=[]
 for bone,channels in clip['bones'].items():
  if bone not in bones:missing.append(bone);continue
  for kind,value in channels.items():
   channel={'position':0,'rotation':1,'scale':2}[kind]; assert not isinstance(value,dict)
   v=list(vector(value,channel))
   for axis,value in enumerate(v):
    if not isinstance(value,str):continue
    assert channel==1 and name=='chair'
    m=SINE.fullmatch(value.replace(' ',''));assert m,(bone,value)
    base=float(m['base'] or 0);phase=float(m['phase'] or 0);rate=float(m['rate']);amp=float(m['amp'])*(1 if axis==0 else -1)
    v[axis]=base;sines.append((bones[bone],axis,phase,rate,amp))
   v=arr(convert(v,channel));tracks.append((bones[bone],channel,v))
 out.append(f'const {n}_TRACKS:&[Track]=&[')
 for i,c,v in tracks:
  out.append(f'Track{{bone:{i},channel:{c},keys:&[Key{{t:0.,pre:{v},post:{v},interp:0}}]}},')
 out.append('];')
 length=clip.get('animation_length',4.0)
 assert all(abs(rate*length/360-round(rate*length/360))<1e-8 for _,_,_,rate,_ in sines)
 assert name!='chair' or clip['loop'] is True
 out.append(f'pub(super) const {n}:Clip=Clip{{length:{f(length)},looping:{str(clip.get("loop",False)).lower()},tracks:{n}_TRACKS}};')
 if name=='chair':
  out.append(f'pub(super) const {n}_SINES:&[SineTrack]=&[')
  for i,axis,phase,rate,amp in sines:out.append(f'SineTrack{{bone:{i},axis:{axis},phase:{f(phase)},rate:{f(rate)},amplitude:{f(amp)}}},')
  out.append('];')
 print(name,len(tracks),len(sines),'missing',missing)
(root/'src/ride_anim_data.rs').write_text('\n'.join(out)+'\n',encoding='utf8',newline='\n')
