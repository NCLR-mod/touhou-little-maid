use horizon_assets::{resolve::{AssetReader,ModelLibrary}, model::CuboidModel,item_model::{ClientItem,ItemModels,Context,DisplayKey,LayerContent,NoEnv,StackView},item_bake::{bake_item_model,SpriteLookup,SpriteMask}};
use std::{collections::BTreeMap, path::PathBuf,sync::Arc};
struct Assets(PathBuf);
impl AssetReader for Assets {fn read_text(&self,loc:&str)->Option<String>{let (ns,path)=loc.split_once(':')?;std::fs::read_to_string(self.0.join(ns).join(path)).ok()}}
impl SpriteLookup for Assets {fn mask(&self,s:&str)->Option<SpriteMask>{let (ns,path)=s.split_once(':')?;let f=std::fs::File::open(self.0.join(ns).join("textures").join(format!("{path}.png"))).ok()?;let mut d=png::Decoder::new(std::io::BufReader::new(f));d.set_transformations(png::Transformations::EXPAND|png::Transformations::STRIP_16);let mut rd=d.read_info().ok()?;let mut b=vec![0;rd.output_buffer_size()?];let info=rd.next_frame(&mut b).ok()?;let n=(info.width*info.height) as usize;let mut mask=vec![false;n];match info.color_type{png::ColorType::Rgba=>for(i,p)in b[..info.buffer_size()].chunks_exact(4).enumerate(){mask[i]=p[3]==0},png::ColorType::GrayscaleAlpha=>for(i,p)in b[..info.buffer_size()].chunks_exact(2).enumerate(){mask[i]=p[1]==0},png::ColorType::Rgb|png::ColorType::Grayscale=>{},_=>return None};Some(SpriteMask{width:info.width as usize,height:info.height as usize,frames:vec![mask]})}}
fn main(){
 let root=PathBuf::from(std::env::args().nth(1).expect("asset folder"));let assets=Arc::new(Assets(root.clone()));
 let ns=root.join("touhou_little_maid");let mut models=BTreeMap::new();
 for n in ["picnic_basket","picnic_basket_3d"]{models.insert(format!("touhou_little_maid:item/{n}"),CuboidModel::from_json(&std::fs::read_to_string(ns.join(format!("models/item/{n}.json"))).unwrap()).unwrap());}
 models.insert("minecraft:item/generated".into(),CuboidModel::from_json(r#"{"parent":"builtin/generated"}"#).unwrap());
 let library=ModelLibrary::with_item_generator(models).unwrap().with_assets(assets.clone());
 let item="touhou_little_maid:picnic_basket";
 let mut items=ItemModels::default();items.definitions.insert(item.into(),ClientItem::from_json(&std::fs::read_to_string(ns.join("items/picnic_basket.json")).unwrap()).unwrap());
 Arc::make_mut(&mut items.prototypes).insert(item.into(),serde_json::json!({"minecraft:item_model":item}));
 let stack=StackView::new(item,1);
 for key in ["gui","thirdperson_lefthand","thirdperson_righthand","firstperson_lefthand","firstperson_righthand","head","ground","fixed","on_shelf"]{
  let display=DisplayKey::parse(key).unwrap();let ctx=Context{display:display.clone(),owner:None,level:None,seed:0};
  let resolved=items.resolve(&stack,&ctx,&NoEnv);
  assert_eq!(resolved.layers.len(),1); let LayerContent::Model{model}=&resolved.layers[0].content else{panic!("expected model")};
  let baked=bake_item_model(&library,assets.as_ref(),model).unwrap();
  if key=="gui"{assert_eq!(model,"touhou_little_maid:item/picnic_basket");assert!(baked.quads.len()>2);assert!(baked.quads.iter().all(|q|q.material.sprite=="touhou_little_maid:item/picnic_basket"));}
  else{assert_eq!(model,"touhou_little_maid:item/picnic_basket_3d");assert_eq!(baked.quads.len(),42);assert!(baked.quads.iter().all(|q|q.material.sprite=="touhou_little_maid:block/original_picnic_basket" && q.uv.iter().flatten().all(|v|v.is_finite()&&*v>=0.&&*v<=1.) && q.positions.iter().flatten().all(|p|p.is_finite())));if key!="on_shelf"{assert!(baked.transform(&display).is_some(),"{key}");}}
  println!("{key}: {model}, {} quads, transform {:?}",baked.quads.len(),baked.transform(&display)); 
 }
}

