"""Convert the three CC BY-NC-SA 4.0 original TLM Joy clips to this port's rig.
Input is the attributed upstream JSON excerpt under assets/.../docs.
No expression evaluation, no interpolation guessed for unsupported channels.
"""
from pathlib import Path
import json, re, math, argparse
def vector(v,channel):
    if isinstance(v,(int,float)): v=[v]*3
    if not isinstance(v,list) or len(v)!=3:raise ValueError(v)
    return v
def convert(v,channel):
    if not all(isinstance(k,(int,float)) and math.isfinite(k) for k in v): raise ValueError(v)
    if channel==0:return [-v[0]/24,v[1]/24,-v[2]/24]
    if channel==1:return [v[0],-v[1],-v[2]]
    return v
def f(v):
    if not math.isfinite(v):raise ValueError(v)
    return f"{v:.8f}"
def arr(v):return "["+",".join(f(x) for x in v)+"]"
# The only source Molang expressions in these clips are constant plus sine in degrees.
SINE=re.compile(r"^(?:(?P<base>-?\d+(?:\.\d+)?)\+)?math\.sin\((?:(?P<phase>-?\d+(?:\.\d+)?)\+)?(?:query|q)\.anim_time\*(?P<rate>\d+(?:\.\d+)?)\)\*(?P<amp>-?\d+(?:\.\d+)?)$")
def make(root):
    doc=root/'assets/touhou_little_maid/docs/original_joy_animations.json'
    src=json.loads(doc.read_text(encoding='utf8'))
    names=re.findall(r'Bone\{name:"([^"]+)"',(root/'src/anim_data.rs').read_text(encoding='utf8'))
    assert len(names)==len(set(names)) and len(names)>80
    bones={n:i for i,n in enumerate(names)}
    out=["// Derived from the attributed upstream animation excerpt; CC BY-NC-SA 4.0.",
         "// Generated via tools/convert_joy_animations.py. Do not hand-edit.",
         "use super::{Clip,Key,Track,SineTrack};"]
    summary={}
    for name in ['bookshelf','computer','keyboard']:
        clip=src['clips'][name]; tracks=[]; sines=[]
        missing=[]
        for bone,channels in clip['bones'].items():
            if bone not in bones:
                missing.append(bone);continue
            i=bones[bone]
            for kind,value in channels.items():
                channel={"position":0,"rotation":1,"scale":2}[kind]
                entries=[(0.,value)] if not isinstance(value,dict) else sorted((float(t),v) for t,v in value.items())
                keys=[]
                for time,k in entries:
                    mode=0
                    if isinstance(k,dict):
                        extra=set(k)-{'pre','post','lerp_mode'}
                        if extra or ('pre' not in k and 'post' not in k):raise ValueError((bone,k))
                        mode={'linear':0,'catmullrom':1,'step':2}[k.get('lerp_mode','linear')]
                        pre=vector(k.get('pre',k.get('post')),channel)
                        post=vector(k.get('post',k.get('pre')),channel)
                    else:
                        pre=post=vector(k,channel)
                    if any(isinstance(x,str) for x in pre+post):
                        assert pre==post and len(entries)==1 and channel==1,(bone,k)
                        pre=list(pre);post=list(post)
                        for axis,v in enumerate(pre):
                            if not isinstance(v,str):continue
                            m=SINE.fullmatch(v.replace(' ',''))
                            if not m:raise ValueError((bone,v))
                            base=float(m['base'] or 0);phase=float(m['phase'] or 0)
                            amp=float(m['amp'])*(1 if axis==0 else -1)
                            sines.append((i,axis,phase,float(m['rate']),amp))
                            pre[axis]=post[axis]=base
                    keys.append(f"Key{{t:{f(time)},pre:{arr(convert(pre,channel))},post:{arr(convert(post,channel))},interp:{mode}}}")
                tracks.append((i,channel,keys))
        assert missing==(['Skirt'] if name=='bookshelf' else []),missing
        # Computer has static keys plus periodic expressions and no explicit duration; all sine rates divide the 4s period.
        length=clip.get('animation_length',4.0)
        assert clip.get('loop') is True
        assert all(abs(rate*length/360-round(rate*length/360))<1e-8 for _,_,_,rate,_ in sines)
        n=name.upper();out.append(f"const {n}_TRACKS: &[Track] = &[")
        for i,channel,keys in tracks:
            out.append(f"Track{{bone:{i},channel:{channel},keys:&[")
            out.extend(x+"," for x in keys);out.append("]},")
        out.append("];")
        out.append(f"pub(super) const {n}: Clip = Clip{{length:{f(length)},looping:true,tracks:{n}_TRACKS}};")
        out.append(f"pub(super) const {n}_SINES: &[SineTrack] = &[")
        for i,axis,phase,rate,amp in sines:out.append(f"SineTrack{{bone:{i},axis:{axis},phase:{f(phase)},rate:{f(rate)},amplitude:{f(amp)}}},")
        out.append("];")
        summary[name]=(len(tracks),sum(len(k) for _,_,k in tracks),len(sines),length,missing)
    dest=root/'src/joy_anim_data.rs'
    dest.write_text("\n".join(out)+"\n",encoding='utf8',newline='\n')
    print(summary)
if __name__ == '__main__':
    p=argparse.ArgumentParser();p.add_argument('root',type=Path,nargs='?',default=Path(__file__).resolve().parents[1]);make(p.parse_args().root)
