#!/usr/bin/env python3
"""Convert official CC BY-NC-SA fairy Bedrock cuboids to NCLR OBJ meshes.
The texture is the unchanged original asset, not redrawn. Meshes are scaled to
the actual maid/fairy size and keep the wing bone pivots for animation."""
import json,math
from pathlib import Path
R=Path(__file__).resolve().parents[1]/'assets/touhou_little_maid'
G=json.loads((R/'docs/original_fairy_geometry.json').read_text())['minecraft:geometry'][0]
B={b['name']:b for b in G['bones']}
TEXTURE=128;SCALE=24;TEX_NAME='original_fairy'
def rotate(q,center,angles):
 x,y,z=[q[i]-center[i] for i in range(3)]
 ax,ay,az=map(math.radians,angles)
 c,s=math.cos(ax),math.sin(ax);y,z=y*c-z*s,y*s+z*c
 c,s=math.cos(ay),math.sin(ay);x,z=x*c+z*s,-x*s+z*c
 c,s=math.cos(az),math.sin(az);x,y=x*c-y*s,x*s+y*c
 return [x+center[0],y+center[1],z+center[2]]
def transform(q,b,c):
 if 'rotation' in c:q=rotate(q,c.get('pivot',b['pivot']),c['rotation'])
 while b:
  if 'rotation' in b:q=rotate(q,b['pivot'],b['rotation'])
  b=B.get(b.get('parent'))
 return [-q[0]/SCALE,q[1]/SCALE,-q[2]/SCALE]
def mesh(name,bones):
 lines=['o '+name,'usemtl fairy'];i=0
 for b in bones:
  for c in b.get('cubes',[]):
   x,y,z=c['origin'];w,h,d=c['size'];x1,y1,z1=x+w,y+h,z+d
   a=c.get('inflate',0.);ax=a if w else 0.;ay=a if h else 0.;az=a if d else 0.;x-=ax;y-=ay;z-=az;x1+=ax;y1+=ay;z1+=az
   u,v=c['uv']
   # Bedrock box UV layout: west, north, east, south, top, bottom.
   sides=[
    ([(x,y1,z),(x,y,z),(x,y,z1),(x,y1,z1)],(u,v+d,d,h)),
    ([(x1,y1,z),(x1,y,z),(x,y,z),(x,y1,z)],(u+d,v+d,w,h)),
    ([(x1,y1,z1),(x1,y,z1),(x1,y,z),(x1,y1,z)],(u+d+w,v+d,d,h)),
    ([(x,y1,z1),(x,y,z1),(x1,y,z1),(x1,y1,z1)],(u+2*d+w,v+d,w,h)),
    ([(x,y1,z),(x,y1,z1),(x1,y1,z1),(x1,y1,z)],(u+d,v,w,d)),
    ([(x,y,z1),(x,y,z),(x1,y,z),(x1,y,z1)],(u+d+w,v,w,d)),
   ]
   for verts,(pu,pv,pw,ph) in sides:
    if pw<=0 or ph<=0:continue
    for q in verts:lines.append('v %.8f %.8f %.8f'%tuple(transform(q,b,c)))
    for s,t in [(pu,pv),(pu,pv+ph),(pu+pw,pv+ph),(pu+pw,pv)]:lines.append('vt %.8f %.8f'%(s/TEXTURE,1-t/TEXTURE))
    lines.append('f '+' '.join(f'{i+j}/{i+j}' for j in range(1,5)));i+=4
 out=R/'models/fairy';out.mkdir(exist_ok=True)
 (out/f'{name}.obj').write_text('\n'.join(lines)+'\n')
 (out/f'{name}.json').write_text(json.dumps({'loader':'neoforge:obj','model':f'touhou_little_maid:models/fairy/{name}.obj','flip_v':True,'shade_quads':False,'textures':{'fairy':'touhou_little_maid:entity/'+TEX_NAME}},indent=2)+'\n')
mesh('body',[b for b in B.values() if b['name'] not in ('wingLeft','wingRight','blink')])
mesh('wing_left',[B['wingLeft']])
mesh('wing_right',[B['wingRight']])

G=json.loads((R/'docs/original_cake_box_geometry.json').read_text())['geometry.model']
B={b['name']:b for b in G['bones']}
TEXTURE=256;SCALE=16;TEX_NAME='original_cake_box'
mesh('box_body',[b for b in B.values() if b['name']!='top'])
mesh('box_top',[B['top']])

G=json.loads((R/'docs/original_tombstone_geometry.json').read_text())['minecraft:geometry'][0]
B={b['name']:b for b in G['bones']}
TEXTURE=64;SCALE=16;TEX_NAME='original_tombstone'
mesh('tombstone',list(B.values()))

G=json.loads((R/'docs/original_cushion_geometry.json').read_text())['geometry.model']
B={b['name']:b for b in G['bones']}
TEXTURE=64;SCALE=16;TEX_NAME='original_cushion'
mesh('cushion',list(B.values()))

# The original baby fairy is a separate authored short-proportion geometry.
G=json.loads((R/'docs/original_baby_fairy_geometry.json').read_text())['minecraft:geometry'][0]
B={b['name']:b for b in G['bones']}
TEXTURE=128;SCALE=24;TEX_NAME='fairy_variants/baby_0'
mesh('baby_body',[b for b in B.values() if b['name'] not in ('wingLeft','wingRight','blink','ChestplateHide')])
mesh('baby_wing_left',[B['wingLeft']]);mesh('baby_wing_right',[B['wingRight']])
# Standalone model aliases share the true source meshes while selecting the
# corresponding unchanged original texture. No custom pixel art is generated.
for category in ('adult','baby'):
 for index in range(19):
  suffix='rick' if index==18 else str(index)
  if category=='adult' and index==0:continue
  for part in ('body','wing_left','wing_right'):
   base=part if category=='adult' else f'baby_{part}'
   name=f'{category}_{index}_{part}'
   (R/'models/fairy'/f'{name}.json').write_text(json.dumps({'loader':'neoforge:obj','model':f'touhou_little_maid:models/fairy/{base}.obj','flip_v':True,'shade_quads':False,'textures':{'fairy':f'touhou_little_maid:entity/fairy_variants/{category}_{suffix}'}},indent=2)+'\n')
