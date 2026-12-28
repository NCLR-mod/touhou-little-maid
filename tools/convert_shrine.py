"""Translate the original CC BY-NC-SA shrine model's face UVs to OBJ."""
import json,math
from pathlib import Path
r=Path(__file__).resolve().parents[1]/'assets/touhou_little_maid'
data=json.loads((r/'docs/original_shrine_geometry.json').read_text())['minecraft:geometry'][0]
def rot(p,c,a):
 x,y,z=[p[i]-c[i] for i in range(3)];ax,ay,az=map(math.radians,a)
 s=math.sin(ax);co=math.cos(ax);y,z=y*co-z*s,y*s+z*co
 s=math.sin(ay);co=math.cos(ay);x,z=x*co+z*s,-x*s+z*co
 s=math.sin(az);co=math.cos(az);x,y=x*co-y*s,x*s+y*co
 return [x+c[0],y+c[1],z+c[2]]
rows=['o shrine','usemtl shrine'];i=0
for b in data['bones']:
 for c in b.get('cubes',[]):
  x,y,z=c['origin'];w,h,d=c['size'];X,Y,Z=x+w,y+h,z+d
  a=c.get('inflate',0);x-=a;y-=a;z-=a;X+=a;Y+=a;Z+=a
  sides={'west':[(x,Y,z),(x,y,z),(x,y,Z),(x,Y,Z)],'north':[(X,Y,z),(X,y,z),(x,y,z),(x,Y,z)],'east':[(X,Y,Z),(X,y,Z),(X,y,z),(X,Y,z)],'south':[(x,Y,Z),(x,y,Z),(X,y,Z),(X,Y,Z)],'up':[(x,Y,z),(x,Y,Z),(X,Y,Z),(X,Y,z)],'down':[(x,y,Z),(x,y,z),(X,y,z),(X,y,Z)]}
  for face,pts in sides.items():
   uv=c['uv'].get(face)
   if not uv:continue
   u,v=uv['uv'];w,h=uv.get('uv_size',[0,0])
   if w==0 or h==0:continue
   for q in pts:
    if 'rotation' in c:q=rot(q,c.get('pivot',b['pivot']),c['rotation'])
    rows.append('v %.8f %.8f %.8f'%(0.5-q[0]/16,q[1]/16,0.5-q[2]/16))
   for U,V in [(u,v),(u,v+h),(u+w,v+h),(u+w,v)]:rows.append('vt %.8f %.8f'%(U/128,1-V/128))
   rows.append('f '+' '.join(f'{i+j}/{i+j}' for j in range(1,5)));i+=4
(r/'models/block/shrine.obj').write_text('\n'.join(rows)+'\n')
(r/'models/block/shrine.json').write_text(json.dumps({'loader':'neoforge:obj','model':'touhou_little_maid:models/block/shrine.obj','flip_v':True,'shade_quads':False,'textures':{'shrine':'touhou_little_maid:block/original_shrine','particle':'minecraft:block/oak_planks'}},indent=2)+'\n')
