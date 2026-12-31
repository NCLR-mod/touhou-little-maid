"""Convert exact TLM 8a3ac5e9 CC BY-NC-SA Joy block geometry to NCLR OBJ."""
import json,math,hashlib,pathlib,sys
r=pathlib.Path(__file__).resolve().parents[1]/'assets/touhou_little_maid'
name=sys.argv[1] if len(sys.argv)>1 else 'picnic_mat'
assert name in ('picnic_mat','picnic_basket_food','picnic_bread','picnic_cake')
gpath=r/'docs/original_picnic_mat_geometry.json'
g=json.loads(gpath.read_text(encoding='utf-8'))['minecraft:geometry'][0]
d=g['description'];tw,th=d['texture_width'],d['texture_height']
bones={b['name']:b for b in g['bones']};assert len(bones)==len(g['bones'])
def rot(p,c,a):
 x,y,z=[p[i]-c[i] for i in range(3)];ax,ay,az=map(math.radians,[-a[0],a[1],-a[2]])
 s=math.sin(ax);co=math.cos(ax);y,z=y*co-z*s,y*s+z*co
 s=math.sin(ay);co=math.cos(ay);x,z=x*co+z*s,-x*s+z*co
 s=math.sin(az);co=math.cos(az);x,y=x*co-y*s,x*s+y*co
 return [x+c[0],y+c[1],z+c[2]]
def transform(p,c,b):
 if 'rotation' in c:p=rot(p,c.get('pivot',b['pivot']),c['rotation'])
 seen=set()
 while b is not None:
  assert b['name'] not in seen;seen.add(b['name'])
  if 'rotation' in b:p=rot(p,b['pivot'],b['rotation'])
  b=bones[b['parent']] if 'parent' in b else None
 return (0.5-p[0]/16,p[1]/16,0.5+p[2]/16)
rows=[f'o {name}',f'usemtl {name}']; i=0;verts=[]
def group(b):
 while b is not None:
  if b['name'] in ('basketHide','breadHide','cakeHide'):
   return {'basketHide':'picnic_basket_food','breadHide':'picnic_bread','cakeHide':'picnic_cake'}[b['name']]
  b=bones[b['parent']] if 'parent' in b else None
 return 'picnic_mat'
for b in g['bones']:
 if group(b)!=name:continue
 for c in b.get('cubes',[]):
  x,y,z=c['origin'];w,h,d=c['size'];X,Y,Z=x+w,y+h,z+d
  a=c.get('inflate',0);ax=a if w else 0.;ay=a if h else 0.;az=a if d else 0.;x-=ax;y-=ay;z-=az;X+=ax;Y+=ay;Z+=az
  sides={'west':[(x,Y,z),(x,y,z),(x,y,Z),(x,Y,Z)],'north':[(X,Y,z),(X,y,z),(x,y,z),(x,Y,z)],'east':[(X,Y,Z),(X,y,Z),(X,y,z),(X,Y,z)],'south':[(x,Y,Z),(x,y,Z),(X,y,Z),(X,Y,Z)],'up':[(x,Y,z),(x,Y,Z),(X,Y,Z),(X,Y,z)],'down':[(x,y,Z),(x,y,z),(X,y,z),(X,y,Z)]}
  uv=c['uv']
  if isinstance(uv,list):
   u,v=uv;w,h,d=c['size']
   uvs={'west':(u,v+d,d,h),'north':(u+d,v+d,w,h),'east':(u+d+w,v+d,d,h),'south':(u+2*d+w,v+d,w,h),'up':(u+d,v,w,d),'down':(u+d+w,v,w,d)}
   uv={k:{'uv':[a,b],'uv_size':[c,d]} for k,(a,b,c,d) in uvs.items()}
  for side,pts in sides.items():
   if side not in uv:continue
   u,v=uv[side]['uv'];w,h=uv[side]['uv_size']
   if w==0 or h==0:continue
   xyz=[transform(q,c,b) for q in pts]
   if len(set(xyz))<3:continue
   for q in xyz:
    assert all(math.isfinite(x) for x in q);verts.append(q);rows.append('v %.8f %.8f %.8f'%q)
   coords=[(u,v),(u,v+h),(u+w,v+h),(u+w,v)]
   for U,V in coords:rows.append('vt %.8f %.8f'%(U/tw,1-V/th))
   rows.append('f '+' '.join(f'{i+j}/{i+j}' for j in (4,3,2,1)));i+=4
assert i>=24
(r/f'models/block/{name}.obj').write_text('\n'.join(rows)+'\n',encoding='utf-8',newline='\n')
(r/f'models/block/{name}.json').write_text(json.dumps({'loader':'neoforge:obj','model':f'touhou_little_maid:models/block/{name}.obj','flip_v':True,'shade_quads':False,'textures':{name:'touhou_little_maid:block/original_picnic_mat','particle':'minecraft:block/oak_planks'}},indent=2)+'\n',encoding='utf-8',newline='\n')
# dynamic model; do not write blockstates
if False:(r/f'blockstates/{name}.json').write_text(json.dumps({'variants':{f'facing={f}':{'model':f'touhou_little_maid:block/{name}','y':y} for f,y in [('north',0),('east',90),('south',180),('west',270)]}},indent=2)+'\n',encoding='utf-8',newline='\n')
print('bones',len(bones),'cuboids',sum(len(b.get('cubes',[])) for b in bones.values()),'quads',i//4,'bounds',[(round(min(x[k] for x in verts),3),round(max(x[k] for x in verts),3)) for k in range(3)])
