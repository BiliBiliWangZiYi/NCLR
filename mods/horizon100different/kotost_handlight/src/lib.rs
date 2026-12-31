use mod_api::*;
#[allow(dead_code)] mod rules;

#[derive(Default)]
struct Addon;
#[mod_api::horizon_mod]
impl Hooks for Addon{

 fn register(&self,r:&mut dyn Registrar,_:&RegistrationContext){let _=r.register_setting(SettingSpec::toggle("held","Свет от предметов",true));}
 fn visuals(&self,h:&dyn ClientHost,e:&mut VisualsEvent<'_>){
  if !h.setting_bool("held").unwrap_or(true){return}
  let Some(p)=h.local_player() else{return};let a=p.entity();
  let Some(b)=h.living(a) else{return};let Some([x,y,z])=a.position(h) else{return};
  let yaw=a.rotation(h).unwrap_or_default()[0].to_radians() as f64;
  let wet=a.is_in_water(h)==Some(true);
  let height=if a.is_shift_key_down(h)==Some(true){0.97}else{1.24};
  for (hand,off) in [(Hand::Main,-0.38),(Hand::Off,0.38)]{
   let Some(stack)=b.hand_item(h,hand) else{continue};
   let id=stack.item().id(h);
   if wet&&rules::fire_item(&id){continue}
   let mut n=rules::item_extra(&id);let mut rgb=0xffc372;
   if let Some(key)=h.item_block(stack.item())&&let Some(state)=h.block_state_default(key){
    n=n.max(h.block_states().light_emission(state).unwrap_or(0));
   }
   if id.ends_with("lava_bucket")||id.ends_with("blaze_rod"){n=n.max(14)}
   if id.contains("soul_")||id.ends_with("sea_lantern"){rgb=0x70eeff}
   if n>0{e.lights.push(ColoredLight::new([x+off*yaw.cos()-0.38*yaw.sin(),y+height,z+off*yaw.sin()+0.38*yaw.cos()],rgb,n as f32*0.68,0.96));}
  }
 }

}
