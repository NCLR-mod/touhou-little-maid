//! Source-derived XP pickup planning, isolated pending native transaction tests.
//! EntityMaid::pickupXPOrb and PickType at upstream 8a3ac5e9.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum PickType { Items, Experience, All }
/// Native award_experience has this per-call limit. When full, leave new XP
/// on the ground instead of deleting it or emitting unbounded death orbs.
pub const XP_LIMIT:i32=1_000_000;
/// Native fairy carrier: 8 P per item, source EntityPowerPoint converts P/4.
pub fn fairy_power_xp(count:u32)->Option<i32>{(1..=64).contains(&count).then_some(count as i32*2)}
pub fn arrow_ready(shake:u8,in_ground:bool,no_physics:bool)->bool{shake==0&&(in_ground||no_physics)}
impl PickType {
    pub fn decode(v: i32)->Option<Self>{match v{0=>Some(Self::Items),1=>Some(Self::Experience),2=>Some(Self::All),_=>None}}
    pub fn encode(self)->i32{match self{Self::Items=>0,Self::Experience=>1,Self::All=>2}}
    pub fn items(self)->bool{self!=Self::Experience}
    pub fn experience(self)->bool{self!=Self::Items}
    pub fn next(self, backwards:bool)->Self{Self::decode((self.encode()+if backwards{2}else{1})%3).unwrap()}
}
impl Default for PickType{fn default()->Self{Self::All}}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum OrbChange { Decrement(u32), Discard }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct XpPlan { pub repair:u32,pub experience:i32,pub orb:OrbChange }
/// One count of a native merged orb. Keep other counts on the ground, not lost
/// or converted into excess experience. The original repairs one eligible
/// randomly chosen damaged Mending stack, then credits value - floor(repair/2).
/// The native host supplies repair potential from actual enchantment effects.
pub fn plan(current:i32,value:i32,count:u32,damage:u32,native_repair:u32)->Option<XpPlan>{
    if current<0||!(1..=32767).contains(&value)||count==0||count>i32::MAX as u32{return None}
    let repair=damage.min(native_repair);
    let remaining=(value as u32).saturating_sub(repair/2) as i32;
    let experience=current.checked_add(remaining)?;
    if experience>XP_LIMIT{return None}
    Some(XpPlan{repair,experience,orb:if count==1{OrbChange::Discard}else{OrbChange::Decrement(count-1)}})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn original_pickup_type_order_default_and_permissions(){
        assert_eq!(PickType::default(),PickType::All);
        for (value,mode,i,x) in [(0,PickType::Items,true,false),(1,PickType::Experience,false,true),(2,PickType::All,true,true)]{
            assert_eq!(PickType::decode(value),Some(mode));assert_eq!(mode.encode(),value);
            assert_eq!((mode.items(),mode.experience()),(i,x));
            assert_eq!(mode.next(false).next(true),mode);
        }
        assert_eq!(PickType::All.next(false),PickType::Items);
        assert_eq!(PickType::Items.next(true),PickType::All);
        assert_eq!(PickType::decode(-1),None);assert_eq!(PickType::decode(3),None);
    }
    #[test]fn mending_one_stack_and_odd_durability(){
        assert_eq!(plan(11,7,1,5,14),Some(XpPlan{repair:5,experience:16,orb:OrbChange::Discard}));
        assert_eq!(plan(11,7,1,50,14),Some(XpPlan{repair:14,experience:11,orb:OrbChange::Discard}));
        assert_eq!(plan(11,7,1,50,21),Some(XpPlan{repair:21,experience:11,orb:OrbChange::Discard}));
        assert_eq!(plan(11,7,1,0,0),Some(XpPlan{repair:0,experience:18,orb:OrbChange::Discard}));
    }
    #[test]fn native_merged_orb_preserves_remaining_counts(){
        assert_eq!(plan(10,3,16,2,6),Some(XpPlan{repair:2,experience:12,orb:OrbChange::Decrement(15)}));
        assert_eq!(plan(10,3,2,0,0).unwrap().orb,OrbChange::Decrement(1));
    }
    #[test]fn source_arrow_readiness(){assert!(arrow_ready(0,true,false));assert!(arrow_ready(0,false,true));assert!(!arrow_ready(1,true,false));assert!(!arrow_ready(255,true,true));assert!(!arrow_ready(0,false,false));}
    #[test]fn source_fairy_power_conversion(){assert_eq!(fairy_power_xp(1),Some(2));assert_eq!(fairy_power_xp(4),Some(8));assert_eq!(fairy_power_xp(64),Some(128));assert_eq!(fairy_power_xp(0),None);assert_eq!(fairy_power_xp(65),None);}
    #[test]fn malformed_or_overflow_does_not_consume(){
        assert!(plan(-1,3,1,0,0).is_none());assert!(plan(0,-1,1,0,0).is_none());
        assert!(plan(0,0,1,0,0).is_none());assert!(plan(0,32768,1,0,0).is_none());
        assert!(plan(0,1,0,0,0).is_none());assert!(plan(0,1,u32::MAX,0,0).is_none());
        assert!(plan(i32::MAX,1,1,0,0).is_none());assert!(plan(XP_LIMIT,1,1,0,0).is_none());assert!(plan(XP_LIMIT-1,1,1,0,0).is_some());
    }
}

