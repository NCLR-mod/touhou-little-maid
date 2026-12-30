"""Convert the official CC BY-NC-SA snack cabinet to native OBJ.
Uses the source's signed cuboids, signed UV extents and face rotation.
No hand-drawn substitute or synthetic glass texture.
"""
import json, math
from pathlib import Path
r=Path(__file__).resolve().parents[1]/'assets/touhou_little_maid'
g=json.loads((r/'docs/original_snack_cabinet_geometry.json').read_text(encoding='utf-8'))['minecraft:geometry'][0]
def rot(p,c,a):
 x,y,z=[p[i]-c[i] for i in range(3)];ax,ay,az=map(math.radians,a)
 s=math.sin(ax);co=math.cos(ax);y,z=y*co-z*s,y*s+z*co
 s=math.sin(ay);co=math.cos(ay);x,z=x*co+z*s,-x*s+z*co
 s=math.sin(az);co=math.cos(az);x,y=x*co-y*s,x*s+y*co
 return [x+c[0],y+c[1],z+c[2]]
def mesh(kind):
 rows=['o snack_cabinet_'+kind,'usemtl cabinet']; i=0
 for b in g['bones']:
  if b['name'] not in ('root',kind):continue
  for c in b.get('cubes',[]):
   x,y,z=c['origin'];w,h,d=c['size'];X,Y,Z=x+w,y+h,z+d
   a=c.get('inflate',0);x-=a;y-=a;z-=a;X+=a;Y+=a;Z+=a
   sides={'west':[(x,Y,z),(x,y,z),(x,y,Z),(x,Y,Z)],'north':[(X,Y,z),(X,y,z),(x,y,z),(x,Y,z)],'east':[(X,Y,Z),(X,y,Z),(X,y,z),(X,Y,z)],'south':[(x,Y,Z),(x,y,Z),(X,y,Z),(X,Y,Z)],'up':[(x,Y,z),(x,Y,Z),(X,Y,Z),(X,Y,z)],'down':[(x,y,Z),(x,y,z),(X,y,z),(X,y,Z)]}
   for face,pts in sides.items():
    uv=c['uv'].get(face)
    if not uv:continue
    u,v=uv['uv'];w,h=uv['uv_size']
    if not w or not h:continue
    for q in pts:
     if 'rotation' in c:q=rot(q,c.get('pivot',b['pivot']),c['rotation'])
     rows.append('v %.8f %.8f %.8f'%(0.5-q[0]/16,q[1]/16,0.5-q[2]/16))
    coords=[(u,v),(u,v+h),(u+w,v+h),(u+w,v)]
    shift=(uv.get('uv_rotation',0)//90)%4
    coords=coords[shift:]+coords[:shift]
    for U,V in coords:rows.append('vt %.8f %.8f'%(U/128,1-V/128))
    rows.append('f '+' '.join(f'{i+j}/{i+j}' for j in range(1,5)));i+=4
 name='snack_cabinet_'+kind
 (r/'models/block'/f'{name}.obj').write_text('\n'.join(rows)+'\n',encoding='utf-8',newline='\n')
 (r/'models/block'/f'{name}.json').write_text(json.dumps({'loader':'neoforge:obj','model':'touhou_little_maid:models/block/'+name+'.obj','flip_v':True,'shade_quads':False,'textures':{'cabinet':'touhou_little_maid:block/original_snack_cabinet','particle':'minecraft:block/oak_planks'}},indent=2)+'\n',encoding='utf-8',newline='\n')
for kind in ('none','full','half'):mesh(kind)
variants={}
for face,y in [('north',0),('east',90),('south',180),('west',270),('up',0),('down',0)]:
 for num,kind in enumerate(('none','full','half')):
  # open is intentionally unconstrained: the stock container opens/closes
  # natively; the original cabinet model has no separate open-door pose.
  variants[f'facing={face},type={num}']={'model':'touhou_little_maid:block/snack_cabinet_'+kind,'y':y}
(r/'blockstates/snack_cabinet.json').write_text(json.dumps({'variants':variants},indent=2)+'\n',encoding='utf-8',newline='\n')
