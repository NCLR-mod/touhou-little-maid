//! Legacy model save compatibility. Model switching was removed on request;
 //! all maids use the original WineFox rig while old saved IDs remain readable.
use mod_api::*;
pub const MAX_MODEL:i32=20;
pub static MODEL:AttachmentType<i32>=AttachmentType{namespace:"touhou_little_maid",name:"builtin_maid_model",default:||0,codec:Some(AttachmentCodec{encode:|v|Ok([("model".into(),Tag::Int(*v))].into()),decode:|d|match d.get(&"model".into()){Some(Tag::Int(n))=>Ok((*n).clamp(0,MAX_MODEL)),_=>Err(AttachmentError::Decode)}}),copy_on_death:false,sync:true};
pub fn chosen(_h:&mut dyn ServerHost,_id:u32)->i32{0}
pub fn name(_n:i32)->&'static str{"酒狐"}
