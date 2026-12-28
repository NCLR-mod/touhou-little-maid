#!/usr/bin/env python3
"""Audit recursively referenced item models/textures against the actual 26.3 client.
Reads only JSON asset definitions and archive member names, not game audio.
"""
import argparse,json,pathlib,zipfile,hashlib
args=argparse.ArgumentParser();args.add_argument('--vanilla-jar',required=True,type=pathlib.Path);a=args.parse_args()
if hashlib.sha1(a.vanilla_jar.read_bytes()).hexdigest()!='e877b6a07acd633fb3bb475002175cec036e7b87':
 raise SystemExit('Expected the official Minecraft Java 26.3 client')
R=pathlib.Path(__file__).resolve().parents[1]; V=zipfile.ZipFile(a.vanilla_jar);vn=set(V.namelist());NS='touhou_little_maid' 
def canon(s):return s if ':' in s else 'minecraft:'+s
def load(id):
 ns,p=canon(id).split(':',1);name=f'assets/{ns}/models/{p}.json'
 if p in ('builtin/generated','builtin/entity','builtin/missing'):return {}
 return json.loads(V.read(name)) if ns=='minecraft' else json.loads((R/name).read_text())
def texture_exists(id):
 ns,p=canon(id).split(':',1);name=f'assets/{ns}/textures/{p}.png';return name in vn if ns=='minecraft' else (R/name).exists()
def flat(id,seen=()):
 if id in seen:raise Exception('model parent cycle '+id)
 d=load(id);parent=d.get('parent')
 base=flat(canon(parent),(*seen,id)) if parent else {}
 return {**base,**d,'textures':{**base.get('textures',{}),**d.get('textures',{})}}
def resolve(v,tex):
 seen=set()
 while v.startswith('#'):
  if v in seen:raise Exception('texture cycle '+v)
  seen.add(v);v=tex.get(v[1:])
  if not v:raise Exception('unbound texture '+str(seen))
 return v
def check(id):
 d=flat(canon(id));t=d.get('textures',{});errors=[]
 for key,v in t.items():
  try:
   res=resolve(v,t)
   if not texture_exists(res):errors.append(f'{key} -> {res} missing')
  except Exception as ex:errors.append(str(ex))
 for el in d.get('elements',[]):
  for f in el.get('faces',{}).values():
   try:
    res=resolve(f['texture'],t)
    if not texture_exists(res):errors.append(f'face -> {res} missing')
   except Exception as ex:errors.append(str(ex))
 return sorted(set(errors))
def walk(v):
 if isinstance(v,dict):
  if v.get('type')=='minecraft:model' and isinstance(v.get('model'),str):yield v['model']
  for child in v.values():yield from walk(child)
 elif isinstance(v,list):
  for child in v:yield from walk(child)
errors=[]
for p in sorted((R/f'assets/{NS}/items').glob('*.json')):
 for m in set(walk(json.loads(p.read_text()))):
  try:
   for err in check(m):errors.append((p.stem,m,err))
  except Exception as e:errors.append((p.stem,m,str(e)))
print(len(list((R/f'assets/{NS}/items').glob('*.json'))),'item definitions;',len(errors),'model/texture errors')
for e in errors:print(*e,sep=' | ')

if errors:raise SystemExit(1)
