"""Convert five attributed original generic maid picnic/eat/drink clips."""
from pathlib import Path
import json,re,sys
from convert_joy_animations import vector,convert,f,arr
root=Path(sys.argv[1])
src=json.loads((root/'assets/touhou_little_maid/docs/home_meal_animation_excerpt.json').read_text(encoding='utf8'))['clips']
bones={n:i for i,n in enumerate(re.findall(r'Bone\{name:"([^"]+)"',(root/'src/anim_data.rs').read_text(encoding='utf8')))}
out=["// Original Touhou Little Maid generic animations: CC BY-NC-SA 4.0.","// Generated from the attributed excerpt with tools/convert_home_meal_animations.py.","use super::{Clip,Key,Track};"]
summary={}
for name,clip in src.items():
 n=name.upper().replace(':','_')
 out.append(f"const {n}_TRACKS: &[Track] = &[")
 missing=[];count=0
 for bone,channels in clip['bones'].items():
  if bone not in bones:
   missing.append(bone);continue
  for key,value in channels.items():
   channel={"position":0,"rotation":1,"scale":2}[key]
   entries=[(0.,value)] if not isinstance(value,dict) else sorted((float(t),v) for t,v in value.items())
   out.append(f"Track{{bone:{bones[bone]},channel:{channel},keys:&[")
   for time,k in entries:
    mode=0
    if isinstance(k,dict):
     assert not set(k)-{'pre','post','lerp_mode'}
     mode={'linear':0,'catmullrom':1,'step':2}[k.get('lerp_mode','linear')]
     pre=vector(k.get('pre',k.get('post')),channel);post=vector(k.get('post',k.get('pre')),channel)
    else:pre=post=vector(k,channel)
    out.append(f"Key{{t:{f(time)},pre:{arr(convert(pre,channel))},post:{arr(convert(post,channel))},interp:{mode}}},")
    count+=1
   out.append("]},")
 assert missing==({"use_mainhand:eat":["RightHandLocator"],"use_offhand:eat":["LeftHandLocator"]}.get(name,[])),missing
 out.append("];")
 length=clip.get("animation_length",1.)
 assert clip.get("loop") is True
 out.append(f"pub(super) const {n}: Clip = Clip{{length:{f(length)},looping:true,tracks:{n}_TRACKS}};")
 summary[name]=(count,missing)
(root/'src/home_meal_anim_data.rs').write_text("\n".join(out)+"\n",encoding='utf8',newline='\n')
print(summary)
