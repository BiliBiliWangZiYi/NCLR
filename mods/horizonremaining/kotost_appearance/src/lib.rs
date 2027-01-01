use mod_api::*;
type Draw<'a>=dyn BlockEntityDrawContext+'a;
const X:[f32;3]=[1.,0.,0.];
const Y:[f32;3]=[0.,1.,0.];
const Z:[f32;3]=[0.,0.,1.];
fn turn(d:&mut Draw<'_>,axis:[f32;3],a:f32,p:[f32;3]){
 d.rotate_about(axis,a,p.map(|v|v/16.));
}
fn swing(age:f32,t:f32,phase:f32)->f32{
 (std::f32::consts::TAU*(age/t+phase)).sin()
}
// This model uses feet-relative pixels. Head and torso poses use shoulder-relative pixels.
fn bone(d:&mut Draw<'_>,q:&PosedPart){
 let p=q.pose;
 d.translate([p.x/16.,1.5-p.y/16.,-p.z/16.]);
 for(axis,a)in [(Z,-p.z_rot),(Y,-p.y_rot),(X,p.x_rot)]{
  if a!=0.{d.rotate_about(axis,a.to_degrees(),[0.;3]);}
 }
 d.scale([p.x_scale,p.y_scale,p.z_scale]);d.translate([0.,-1.5,0.]);
}
const ACTIONS:[(&str,&str,&str);3]=[
 ("pet","keypad.1","Погладить ушко"),
 ("scratch","keypad.2","Почесать ушко"),
 ("hold","keypad.3","Подержать хвост"),
];
#[derive(Clone,Copy,Default)]
struct Motion{kind:usize,tick:u32,origin:Option<[f64;3]>}
fn ease(v:f32)->f32{let v=v.clamp(0.,1.);v*v*(3.-2.*v)}
impl Motion{
 fn sample(self,partial:f32)->[f32;3]{
  let t=self.tick as f32+partial;
  let end=if self.kind==3{84.}else{54.};
  let w=ease(t/11.)*ease((end-t)/10.);
  match self.kind{
   1=>[w,w*swing(t,17.,0.),0.],
   2=>[w,w*swing(t,5.8,0.),0.],
   3=>[0.,0.,w],
   _=>[0.;3]
  }
 }
}
fn free(h:&dyn ClientHost)->bool{
 let Some(p)=h.local_player() else{return false};
 let a=p.entity();
 let Some(b)=h.living(a) else{return false};
 a.is_shift_key_down(h)!=Some(true) && h.local_item_use().is_none()
  && b.hand_item(h,Hand::Main).is_none() && b.hand_item(h,Hand::Off).is_none()
  && b.equipment(h,EquipmentSlot::Chest).is_none()
}
fn gesture_arm(d:&mut Draw<'_>,[pet,rub,hold]:[f32;3])->bool{
 let shoulder=[-5.8,22.,0.];
 d.push();
 turn(d,Z,-178.*pet-5.*rub-9.*hold,shoulder);
 turn(d,X,6.*rub-5.*hold,shoulder);
 let faces=[Some(CubeFace::new("block/white_concrete").with_uv([0.,0.,16.,16.]));6];
 let ok=d.cube([-7.6,15.,-1.8],[-4.,23.7,1.8],faces,0x353545);
 if ok{
  d.cube([-7.72,14.4,-1.92],[-3.88,15.7,1.92],faces,0xa9aac0);
  d.cube([-7.42,12.,-1.62],[-4.18,14.5,1.62],faces,0xe4e4ee);
 }
 d.pop();ok
}
#[derive(Default)]
struct Appearance(std::sync::Mutex<Motion>);
impl Appearance{
 fn motion(&self)->Motion{self.0.lock().map(|m|*m).unwrap_or_default()}
 fn pose(&self,h:&dyn ClientHost,m:&MobRender<'_>)->[f32;3]{
  let a=self.motion();
  if a.kind==0 || m.hurt_time>0 || m.death_time>0 || m.walk_speed>0.15
    || (a.kind!=3&&(m.head_yaw.abs()>14.||m.pitch.abs()>12.)) || !free(h){return [0.;3]}
  a.sample(m.partial)
 }
}
#[mod_api::horizon_mod]
impl Hooks for Appearance {
 fn register(&self,r:&mut dyn Registrar,_:&RegistrationContext){
   let _=r.register_setting(SettingSpec::toggle("ears","Ушки",true));
   let _=r.register_setting(SettingSpec::toggle("tail","Хвост",true));
   for (key,code,label) in ACTIONS {
    r.register_key_mapping(KeyRegistration::new(key,&format!("key.keyboard.{code}")).label(label).context(KeyConflictContext::InGame));
   }
 }
 fn client_tick_post(&self,h:&mut dyn ClientHost,_:&mut ClientTickPostEvent){
  if h.is_paused(){return}
  let mut a=self.motion();
  if a.kind!=0{a.tick+=1;if a.tick>=(if a.kind==3{84}else{54}){a=Motion::default()}}
  for (i,(key,_,_)) in ACTIONS.iter().enumerate(){
   if h.consume_click("kotost_appearance",key) && a.kind==0 && h.setting_bool(if i==2{"tail"}else{"ears"}).unwrap_or(true){
    a=Motion{kind:i+1,tick:0,origin:h.local_player().and_then(|p|p.entity().position(h))};
   }
  }
  // Remote render proxies report on_ground=false even while idling on a solid floor.
  // Stop the gesture on real movement, including a jump or fall.
  let moved=||match (a.origin,h.local_player().and_then(|p|p.entity().position(h))){
   (Some([x,y,z]),Some([u,v,w]))=>(u-x).abs()>0.12 || (v-y).abs()>0.08 || (w-z).abs()>0.12,
   _=>true,
  };
  if a.kind!=0 && (moved() || !free(h)){a=Motion::default()}
  if let Ok(mut state)=self.0.lock(){*state=a;}
 }
 fn render_hand(&self,h:&dyn ClientHost,e:&mut RenderHandEvent<'_,'_>)->Flow{
  let arm=&mut *e.render;
  if arm.hand==Hand::Main && arm.stack.is_none() && arm.swing==0. && self.motion().kind!=0 && free(h){
   let [pet,rub,hold]=self.motion().sample(arm.partial);
   arm.translation[0]-=0.11*pet+0.07*hold;
   arm.translation[1]+=0.29*pet+0.024*rub-0.09*hold;
   arm.rotation[0]-=23.*pet+4.*rub;
   arm.rotation[2]+=12.*pet-9.*hold;
  }
  Flow::Continue
 }
 fn render_player_pre(&self,h:&dyn ClientHost,e:&mut RenderPlayerPreEvent<'_>)->Flow{
  if e.who.local{
   let pose=self.pose(h,e.player);
   if pose[0]+pose[2]>0. && gesture_arm(&mut *e.draw,pose){
    e.hidden.hide(HumanoidPart::RightArm);
   }
  }
  Flow::Continue
 }
 fn render_player_post(&self,h:&dyn ClientHost,e:&mut RenderPlayerPostEvent<'_>){
   if !e.who.local{return}
   let m=e.player;
   let t=m.age;
   let [pet,rub,hold]=self.pose(h,m);
   let flick=|offset:f32|{
    let u=(t+offset).rem_euclid(113.);
    if u<9.{swing(u,9.,0.)*ease((9.-u)/5.)}else{0.}
   };
   let gait=m.walk_speed.clamp(0.,1.);
   let wave=|phase:f32|swing(t,52.,phase)*0.45+swing(m.walk_position,10.,phase)*gait*0.55;
   let curl=|idle:f32,held:f32|idle+(held-idle)*hold;
   let d=&mut *e.draw;
   let crouch=h.local_player().and_then(|p|p.entity().is_shift_key_down(h)).unwrap_or(false);
   let head=e.parts.and_then(|ps|ps.get(HumanoidPart::Head));
   if h.setting_bool("ears").unwrap_or(true)&&head.is_none_or(|q|q.visible) {
    d.push();
    if let Some(q)=head{bone(d,&q)}else{
     if crouch { d.translate([0.,-0.25,0.]); }
     turn(d,Y,-m.head_yaw,[0.,24.,0.]);
     turn(d,X,m.pitch,[0.,24.,0.]);
    }
    // Seat the roots under the outer skin layer in the player draw space.
    d.translate([0.,-1.8/16.,0.]);
    d.push(); // ear_left
    turn(d,Z,-8.-3.*swing(t,62.,0.)-12.*flick(0.)-7.*pet,[3.0,32.0,-0.5]);
    turn(d,X,0.0+(10.0)*swing(t,80.0,0.3),[3.0,32.0,-0.5]);
    {
    let uv=[[2.0,0.0,3.5,0.5],[0.5,0.0,2.0,0.5],[2.5,0.5,4.0,1.5],[0.5,0.5,2.0,1.5],[0.0,0.5,0.5,1.5],[2.0,0.5,2.5,1.5]];
    let a=[1.5,32.0,-1.0];let b=[4.5,34.0,0.0];
    if !d.cube(a,b,uv.map(|r|Some(CubeFace::new("kotost_appearance:block/ears").with_uv(r))),0xffffff){
     d.cube(a,b,[Some(CubeFace::new("block/white_concrete").with_uv([0.,0.,16.,16.]));6],0xf2f2f8);
    }
    }
    {
    let uv=[[1.5,2.0,2.5,2.5],[0.5,2.0,1.5,2.5],[2.0,2.5,3.0,3.0],[0.5,2.5,1.5,3.0],[0.0,2.5,0.5,3.0],[1.5,2.5,2.0,3.0]];
    let a=[2.5,34.0,-1.0];let b=[4.5,35.0,0.0];
    if !d.cube(a,b,uv.map(|r|Some(CubeFace::new("kotost_appearance:block/ears").with_uv(r))),0xffffff){
     d.cube(a,b,[Some(CubeFace::new("block/white_concrete").with_uv([0.,0.,16.,16.]));6],0xf2f2f8);
    }
    }
    {
    let uv=[[1.0,3.5,1.5,4.0],[0.5,3.5,1.0,4.0],[1.5,4.0,2.0,4.5],[0.5,4.0,1.0,4.5],[0.0,4.0,0.5,4.5],[1.0,4.0,1.5,4.5]];
    let a=[3.5,35.0,-1.0];let b=[4.5,36.0,0.0];
    if !d.cube(a,b,uv.map(|r|Some(CubeFace::new("kotost_appearance:block/ears").with_uv(r))),0xffffff){
     d.cube(a,b,[Some(CubeFace::new("block/white_concrete").with_uv([0.,0.,16.,16.]));6],0x4e4e5a);
    }
    }
    d.pop();
    d.push(); // ear_right
    turn(d,Z,8.+3.*swing(t,58.,0.1)+13.*flick(41.)+22.*pet+6.*rub,[-3.0,32.0,-0.5]);
    turn(d,X,6.*swing(t,80.,0.8)+18.*pet+8.*rub,[-3.0,32.0,-0.5]);
    {
    let uv=[[3.5,0.0,2.0,0.5],[2.0,0.0,0.5,0.5],[4.0,0.5,2.5,1.5],[2.0,0.5,0.5,1.5],[2.5,0.5,2.0,1.5],[0.5,0.5,0.0,1.5]];
    let a=[-4.5,32.0,-1.0];let b=[-1.5,34.0,0.0];
    if !d.cube(a,b,uv.map(|r|Some(CubeFace::new("kotost_appearance:block/ears").with_uv(r))),0xffffff){
     d.cube(a,b,[Some(CubeFace::new("block/white_concrete").with_uv([0.,0.,16.,16.]));6],0xf2f2f8);
    }
    }
    {
    let uv=[[2.5,2.0,1.5,2.5],[1.5,2.0,0.5,2.5],[3.0,2.5,2.0,3.0],[1.5,2.5,0.5,3.0],[2.0,2.5,1.5,3.0],[0.5,2.5,0.0,3.0]];
    let a=[-4.5,34.0,-1.0];let b=[-2.5,35.0,0.0];
    if !d.cube(a,b,uv.map(|r|Some(CubeFace::new("kotost_appearance:block/ears").with_uv(r))),0xffffff){
     d.cube(a,b,[Some(CubeFace::new("block/white_concrete").with_uv([0.,0.,16.,16.]));6],0xf2f2f8);
    }
    }
    {
    let uv=[[1.5,3.5,1.0,4.0],[1.0,3.5,0.5,4.0],[2.0,4.0,1.5,4.5],[1.0,4.0,0.5,4.5],[1.5,4.0,1.0,4.5],[0.5,4.0,0.0,4.5]];
    let a=[-4.5,35.0,-1.0];let b=[-3.5,36.0,0.0];
    if !d.cube(a,b,uv.map(|r|Some(CubeFace::new("kotost_appearance:block/ears").with_uv(r))),0xffffff){
     d.cube(a,b,[Some(CubeFace::new("block/white_concrete").with_uv([0.,0.,16.,16.]));6],0x4e4e5a);
    }
    }
    d.pop();
    d.pop();
   }
   if h.setting_bool("tail").unwrap_or(true) {
    d.push();
    if let Some(q)=e.parts.and_then(|ps|ps.get(HumanoidPart::Body)){bone(d,&q)}
    else if crouch {turn(d,X,-24.,[0.,12.,0.]);}
    d.push(); // tail_base
    turn(d,Y,curl(-21.*wave(0.),40.),[0.0,13.5,-1.5]);
    turn(d,X,curl(-22.+4.*gait,0.),[0.0,13.5,-1.5]);
    {
    let uv=[[3.0,0.0,4.0,2.0],[2.0,0.0,3.0,2.0],[5.0,2.0,6.0,3.0],[2.0,2.0,3.0,3.0],[0.0,2.0,2.0,3.0],[3.0,2.0,5.0,3.0]];
    let a=[-1.0,12.5,-5.5];let b=[1.0,14.5,-1.5];
    if !d.cube(a,b,uv.map(|r|Some(CubeFace::new("kotost_appearance:block/tail").with_uv(r))),0xffffff){
     d.cube(a,b,[Some(CubeFace::new("block/white_concrete").with_uv([0.,0.,16.,16.]));6],0xf4f4f8);
    }
    }
    d.push(); // tail_mid
    turn(d,Y,curl(-15.*wave(-0.09),58.),[0.0,13.5,-5.5]);
    turn(d,X,curl(38.,0.),[0.0,13.5,-5.5]);
    {
    let uv=[[3.5,3.0,5.0,5.0],[2.0,3.0,3.5,5.0],[5.5,5.0,7.0,6.5],[2.0,5.0,3.5,6.5],[0.0,5.0,2.0,6.5],[3.5,5.0,5.5,6.5]];
    let a=[-1.75,11.75,-9.75];let b=[1.75,15.25,-5.25];
    if !d.cube(a,b,uv.map(|r|Some(CubeFace::new("kotost_appearance:block/tail").with_uv(r))),0xffffff){
     d.cube(a,b,[Some(CubeFace::new("block/white_concrete").with_uv([0.,0.,16.,16.]));6],0xf4f4f8);
    }
    }
    d.push(); // tail_top
    turn(d,Y,curl(-12.*wave(-0.18),70.),[0.0,13.5,-9.5]);
    turn(d,X,curl(46.+7.*swing(t,50.,0.25),0.),[0.0,13.5,-9.5]);
    {
    let uv=[[3.5,6.5,5.0,8.5],[2.0,6.5,3.5,8.5],[5.5,8.5,7.0,10.0],[2.0,8.5,3.5,10.0],[0.0,8.5,2.0,10.0],[3.5,8.5,5.5,10.0]];
    let a=[-1.75,11.75,-13.75];let b=[1.75,15.25,-9.25];
    if !d.cube(a,b,uv.map(|r|Some(CubeFace::new("kotost_appearance:block/tail").with_uv(r))),0xffffff){
     d.cube(a,b,[Some(CubeFace::new("block/white_concrete").with_uv([0.,0.,16.,16.]));6],0xf4f4f8);
    }
    }
    d.push(); // tail_tip
    turn(d,X,curl(34.+10.*swing(t,38.,0.45),4.*swing(t,38.,0.)),[0.0,13.5,-13.5]);
    {
    let uv=[[2.0,10.0,3.0,11.0],[1.0,10.0,2.0,11.0],[3.0,11.0,4.0,12.0],[1.0,11.0,2.0,12.0],[0.0,11.0,1.0,12.0],[2.0,11.0,3.0,12.0]];
    let a=[-1.25,12.25,-15.25];let b=[1.25,14.75,-12.75];
    if !d.cube(a,b,uv.map(|r|Some(CubeFace::new("kotost_appearance:block/tail").with_uv(r))),0xffffff){
     d.cube(a,b,[Some(CubeFace::new("block/white_concrete").with_uv([0.,0.,16.,16.]));6],0xf4f4f8);
    }
    }
    d.pop();
    d.pop();
    d.pop();
    d.pop();
    d.pop();
   }
 }
}
