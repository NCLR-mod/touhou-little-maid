from pathlib import Path
import json, math, sys, struct, shutil, hashlib
w=Path(__file__).resolve().parents[1]; ref=w/'assets/touhou_little_maid/docs/backpack'
r=w/'assets/touhou_little_maid'
names=['small_backpack','middle_backpack','big_backpack','crafting_table_backpack','furnace_backpack','tank_backpack','ender_chest_backpack']
for name in names:
    geo=ref/(name+'.json')
    g=json.loads(geo.read_text(encoding='utf8'))['minecraft:geometry'][0]
    desc=g['description'];tw,th=desc['texture_width'],desc['texture_height']
    png=r/'textures/entity/backpack'/(name+'.png'); assert struct.unpack('>II',png.read_bytes()[16:24])==(tw,th)
    bones={x['name']:x for x in g['bones']}
    def rot(p,c,a):
        x,y,z=[p[i]-c[i] for i in range(3)]
        ax,ay,az=map(math.radians,a)
        s,k=math.sin(ax),math.cos(ax);y,z=y*k-z*s,y*s+z*k
        s,k=math.sin(ay),math.cos(ay);x,z=x*k+z*s,-x*s+z*k
        s,k=math.sin(az),math.cos(az);x,y=x*k-y*s,x*s+y*k
        return [x+c[0],y+c[1],z+c[2]]
    def transform(p,c,bone):
        if 'rotation' in c:p=rot(p,c.get('pivot',bone['pivot']),c['rotation'])
        seen=set()
        while bone:
            assert bone['name'] not in seen;seen.add(bone['name'])
            if 'rotation' in bone:p=rot(p,bone['pivot'],bone['rotation'])
            bone=bones.get(bone.get('parent'))
        return [-p[0]/24,p[1]/24,-p[2]/24]
    rows=['o '+name,'usemtl pack']; i=0; verts=[]
    for bone in bones.values():
        for c in bone.get('cubes',[]):
            x,y,z=c['origin'];w0,h,d=c['size'];X,Y,Z=x+w0,y+h,z+d
            a=c.get('inflate',0.);ax=a if w0 else 0.;ay=a if h else 0.;az=a if d else 0.
            x-=ax;y-=ay;z-=az;X+=ax;Y+=ay;Z+=az
            faces={'west':[(x,Y,z),(x,y,z),(x,y,Z),(x,Y,Z)],'north':[(X,Y,z),(X,y,z),(x,y,z),(x,Y,z)],'east':[(X,Y,Z),(X,y,Z),(X,y,z),(X,Y,z)],'south':[(x,Y,Z),(x,y,Z),(X,y,Z),(X,Y,Z)],'up':[(x,Y,z),(x,Y,Z),(X,Y,Z),(X,Y,z)],'down':[(x,y,Z),(x,y,z),(X,y,z),(X,y,Z)]}
            uv=c['uv']
            if isinstance(uv,list):
                u,v=uv
                uv={k:{'uv':[a,b],'uv_size':[c,d]} for k,(a,b,c,d) in {'west':(u,v+d,d,h),'north':(u+d,v+d,w0,h),'east':(u+d+w0,v+d,d,h),'south':(u+2*d+w0,v+d,w0,h),'up':(u+d,v,w0,d),'down':(u+d+w0,v,w0,d)}.items()}
            for side,pts in faces.items():
                if side not in uv:continue
                u,v=uv[side]['uv'];pw,ph=uv[side]['uv_size']
                if not pw or not ph:continue
                xyz=[transform(q,c,bone) for q in pts]
                if len(set(tuple(q) for q in xyz))<3:continue
                for q in xyz:
                    assert all(math.isfinite(v) for v in q);verts.append(q);rows.append('v %.8f %.8f %.8f'%tuple(q))
                for U,V in [(u,v),(u,v+ph),(u+pw,v+ph),(u+pw,v)]:
                    assert -0.001<=U<=tw+.001 and -.001<=V<=th+.001,(name,side,U,V,tw,th)
                    rows.append('vt %.8f %.8f'%(U/tw,1-V/th))
                rows.append('f '+' '.join(f'{i+j}/{i+j}' for j in range(1,5)));i+=4
    assert i>=24
    out=r/'models/backpack';out.mkdir(parents=True,exist_ok=True)
    (out/(name+'.obj')).write_text('\n'.join(rows)+'\n',encoding='utf8',newline='\n')
    (out/(name+'.json')).write_text(json.dumps({'loader':'neoforge:obj','model':f'touhou_little_maid:models/backpack/{name}.obj','flip_v':True,'shade_quads':False,'textures':{'pack':f'touhou_little_maid:entity/backpack/{name}'}},indent=2)+'\n',encoding='utf8',newline='\n')
    tx=r/'textures/entity/backpack';tx.mkdir(parents=True,exist_ok=True)
    docs=r/'docs/backpack';docs.mkdir(exist_ok=True)
    print(name,i//4,'quads',[(round(min(q[k] for q in verts),3),round(max(q[k] for q in verts),3)) for k in range(3)])
