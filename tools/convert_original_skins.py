#!/usr/bin/env python3
"""Offline conversion of original licensed default maid models, no new art.
Split each original bone hierarchy into head/body/limb meshes to permit
bounded native animation; original cube UVs and authored pixels retained."""
import json,math
from pathlib import Path
R=Path(__file__).resolve().parents[1]/'assets/touhou_little_maid'
NAMES=['hakurei_reimu','kirisame_marisa','izayoi_sakuya'];PARTS=['head','body','armRight','armLeft','legRight','legLeft']
def rotate(p,center,angles):
 x,y,z=[p[i]-center[i] for i in range(3)];ax,ay,az=map(math.radians,angles)
 c,s=math.cos(ax),math.sin(ax);y,z=y*c-z*s,y*s+z*c
 c,s=math.cos(ay),math.sin(ay);x,z=x*c+z*s,-x*s+z*c
 c,s=math.cos(az),math.sin(az);x,y=x*c-y*s,x*s+y*c
 return [x+center[0],y+center[1],z+center[2]]
pivots=[]
for name in NAMES:
 d=json.loads((R/'docs/original_skins'/f'{name}.json').read_text())
 g=d.get('geometry.model') or d['minecraft:geometry'][0];wtex=g.get('texturewidth') or g['description']['texture_width'];htex=g.get('textureheight') or g['description']['texture_height']
 B={b['name']:b for b in g['bones']}
 def root(b):
  while b.get('parent') in B:b=B[b['parent']]
  return b['name']
 def transform(q,b,c):
  if 'rotation' in c:q=rotate(q,c.get('pivot',b['pivot']),c['rotation'])
  while b:
   if 'rotation' in b:q=rotate(q,b['pivot'],b['rotation'])
   b=B.get(b.get('parent'))
  return [-q[0]/16,q[1]/16,-q[2]/16]
 pivots.append([[-B[part]['pivot'][0]/16,B[part]['pivot'][1]/16,-B[part]['pivot'][2]/16] for part in PARTS])
 for part in PARTS:
  namepart=f'{name}_{part.lower()}'
  lines=['o '+namepart,'usemtl skin'];i=0
  for b in B.values():
   if root(b)!=part or b['name']=='blink':continue
   for c in b.get('cubes',[]):
    x,y,z=c['origin'];w,h,d=c['size'];X,Y,Z=x+w,y+h,z+d
    a=c.get('inflate',0.);ax=a if w else 0.;ay=a if h else 0.;az=a if d else 0.
    x-=ax;y-=ay;z-=az;X+=ax;Y+=ay;Z+=az
    u,v=c['uv']
    faces=[
      ([(x,Y,z),(x,y,z),(x,y,Z),(x,Y,Z)],(u,v+d,d,h)),
      ([(X,Y,z),(X,y,z),(x,y,z),(x,Y,z)],(u+d,v+d,w,h)),
      ([(X,Y,Z),(X,y,Z),(X,y,z),(X,Y,z)],(u+d+w,v+d,d,h)),
      ([(x,Y,Z),(x,y,Z),(X,y,Z),(X,Y,Z)],(u+2*d+w,v+d,w,h)),
      ([(x,Y,z),(x,Y,Z),(X,Y,Z),(X,Y,z)],(u+d,v,w,d)),
      ([(x,y,Z),(x,y,z),(X,y,z),(X,y,Z)],(u+d+w,v,w,d))]
    mirror=c.get('mirror',b.get('mirror',False))
    for pts,(pu,pv,pw,ph) in faces:
     if pw<=0 or ph<=0:continue
     for q in pts:lines.append('v %.8f %.8f %.8f'%tuple(transform(q,b,c)))
     uv=[(pu,pv),(pu,pv+ph),(pu+pw,pv+ph),(pu+pw,pv)]
     if mirror:uv=[(pu+pw-(s-pu),t) for s,t in uv]
     for s,t in uv:lines.append('vt %.8f %.8f'%(s/wtex,1-t/htex))
     lines.append('f '+' '.join(f'{i+j}/{i+j}' for j in range(1,5)));i+=4
  out=R/'models/original_skins';out.mkdir(exist_ok=True)
  (out/f'{namepart}.obj').write_text('\n'.join(lines)+'\n')
  (out/f'{namepart}.json').write_text(json.dumps({'loader':'neoforge:obj','model':f'touhou_little_maid:models/original_skins/{namepart}.obj','flip_v':True,'shade_quads':False,'textures':{'skin':f'touhou_little_maid:entity/original_skins/{name}'}},indent=2)+'\n')
print('original part pivots',pivots)
