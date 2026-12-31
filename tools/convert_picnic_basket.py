"""Convert exact TLM 8a3ac5e9 CC BY-NC-SA portable picnic basket geometry to NCLR OBJ."""
import json,math,hashlib,pathlib,sys
r=pathlib.Path(__file__).resolve().parents[1]/'assets/touhou_little_maid'
name='picnic_basket_3d'

gpath=r/'docs/original_picnic_basket_geometry.json'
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
for b in g['bones']:
 for c in b.get('cubes',[]):
  x,y,z=c['origin'];w,h,d=c['size'];X,Y,Z=x+w,y+h,z+d
  a=c.get('inflate',0);ax=a if w else 0.;ay=a if h else 0.;az=a if d else 0.;x-=ax;y-=ay;z-=az;X+=ax;Y+=ay;Z+=az
  sides={'west':[(x,Y,z),(x,y,z),(x,y,Z),(x,Y,Z)],'north':[(X,Y,z),(X,y,z),(x,y,z),(x,Y,z)],'east':[(X,Y,Z),(X,y,Z),(X,y,z),(X,Y,z)],'south':[(x,Y,Z),(x,y,Z),(X,y,Z),(X,Y,Z)],'up':[(x,Y,z),(x,Y,Z),(X,Y,Z),(X,Y,z)],'down':[(x,y,Z),(x,y,z),(X,y,z),(X,y,Z)]}
  u,v=c['uv'];uvs={'west':(u,v+d,d,h),'north':(u+d,v+d,w,h),'east':(u+d+w,v+d,d,h),'south':(u+2*d+w,v+d,w,h),'up':(u+d,v,w,d),'down':(u+d+w,v,w,d)}
  for side,pts in sides.items():
   u,v,w,h=uvs[side]
   if w<=0 or h<=0:continue
   xyz=[transform(q,c,b) for q in pts]
   if len(set(xyz))<3:continue
   for q in xyz:
    assert all(math.isfinite(x) for x in q);verts.append(q);rows.append('v %.8f %.8f %.8f'%q)
   coords=[(u,v),(u,v+h),(u+w,v+h),(u+w,v)]
   for U,V in coords:rows.append('vt %.8f %.8f'%(U/tw,1-V/th))
   rows.append('f '+' '.join(f'{i+j}/{i+j}' for j in (4,3,2,1)));i+=4
assert len(bones)==4 and i==42*4
(r/f'models/item/{name}.obj').write_text('\n'.join(rows)+'\n',encoding='utf-8',newline='\n')
source=json.loads((r/'docs/original_picnic_basket_item_model.json').read_text(encoding='utf8'))
model={'loader':'neoforge:obj','model':f'touhou_little_maid:models/item/{name}.obj','flip_v':True,'shade_quads':False,'render_type':'minecraft:cutout','gui_light':source['gui_light'],'textures':{name:'touhou_little_maid:block/original_picnic_basket','particle':'touhou_little_maid:block/original_picnic_basket'},'display':source['display']}
(r/f'models/item/{name}.json').write_text(json.dumps(model,indent=2)+'\n',encoding='utf8',newline='\n')
leaf=lambda n:{'type':'minecraft:model','model':f'touhou_little_maid:item/{n}'}
item={'model':{'type':'minecraft:select','property':'minecraft:display_context','cases':[{'when':'gui','model':leaf('picnic_basket')}],'fallback':leaf(name)}}
(r/'items/picnic_basket.json').write_text(json.dumps(item,indent=2)+'\n',encoding='utf8',newline='\n')
print('bones',len(bones),'cuboids',sum(len(b.get('cubes',[])) for b in bones.values()),'quads',i//4,'bounds',[(round(min(x[k] for x in verts),3),round(max(x[k] for x in verts),3)) for k in range(3)])
