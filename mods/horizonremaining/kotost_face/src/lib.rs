use mod_api::*;

#[allow(dead_code)]mod hair;
#[allow(dead_code)]mod tex;
fn color(c:u32)->u32{((c&255)<<16)|(c&0xff00)|((c>>16)&255)}
type Face=(usize,[[f32;3];4],u32,usize);
fn mesh()->&'static [Face]{
 static MESH:std::sync::OnceLock<Vec<Face>>=std::sync::OnceLock::new();
 MESH.get_or_init(||hair::PALADIN_QUADS.iter().map(|q|{
  let d=q[0] as usize;let a=d/2;let u=(a+1)%3;let v=(a+2)%3;
  let point=|i:i16,j:i16|{
   let mut b=[0.;3];b[a]=q[1] as f32+(d%2) as f32;b[u]=i as f32;b[v]=j as f32;
   let p:[f32;3]=std::array::from_fn(|s|(hair::ORIGIN[s]+b[s]*hair::CELL)/16.);
   [p[0],-p[1],-p[2]]
  };
  let mut vs=[point(q[2],q[3]),point(q[4],q[3]),point(q[4],q[5]),point(q[2],q[5])];
  if d%2==0{vs.reverse()}
  (d,vs,color(tex::PALADIN_HAIR_PAL[q[6] as usize]),q[7] as usize)
 }).collect())
}
fn layer(d:&mut dyn BlockEntityDrawContext,rs:&[(u8,u8,u8,u8,u32)],a:f32,b:f32,z:f32){
 for &(x,y,u,v,c) in rs{
  let pt=|i:u8,j:u8|[(a+i as f32*0.25-4.)/16.,(8.-b-j as f32*0.25)/16.,z/16.];
  d.quad("block/white_concrete",[pt(x,y),pt(x,v),pt(u,v),pt(u,y)],[0.,0.,16.,16.],color(c));
 }
}

#[derive(PayloadCodec)]
struct Mask {id:VarInt, active:VarInt}
use std::sync::{OnceLock,Mutex};
use std::collections::BTreeSet;
static VISIBLE:Mutex<BTreeSet<u32>>=Mutex::new(BTreeSet::new());
#[derive(Default)]
struct Addon{
 sync:OnceLock<ToClient<Mask>>,
 last:Mutex<(u32,BTreeSet<u32>,BTreeSet<u32>)>,
}

#[mod_api::horizon_mod]
impl Hooks for Addon{

 fn register(&self,r:&mut dyn Registrar,_:&RegistrationContext){
   let _=r.register_setting(SettingSpec::toggle("all","Показывать на своём персонаже без диадемы",false));
   let mut handlers=r.payload_handlers();
   let mut reg=handlers.registrar("1");
   let channel=reg.play_to_client_typed::<Mask>(PayloadId("kotost_face:mask".into()),|v,_|{
    if let Ok(mut ids)=VISIBLE.lock(){
     if v.active.0==1 {ids.insert(v.id.0 as u32);} else {ids.remove(&(v.id.0 as u32));}
    }
    Ok(())
   });
   let _=self.sync.set(channel);
 }
 fn client_disconnecting(&self,_:&dyn ClientHost,_:&mut ClientDisconnectingEvent){
  if let Ok(mut ids)=VISIBLE.lock(){ids.clear();}
 }
 fn server_tick(&self,h:&mut dyn ServerHost,e:&mut ServerTickEvent<'_>){
  if !matches!(e.phase,ServerTickPhase::ServerTickEnd{..}){return}
  let Some(ch)=self.sync.get() else{return};
  let Ok(mut last)=self.last.lock() else{return};
  last.0=(last.0+1)%100;
  if last.0%5!=0{return}
  let players=h.players().server_players();
  let present:BTreeSet<_>=players.iter().map(|p|p.entity().id()).collect();
  let masks:BTreeSet<_>=players.iter().filter_map(|p|{
    let a=p.entity();
    let hat=h.living(a)?.equipment(h,EquipmentSlot::Head)?;
    hat.item().id(h).ends_with(":paladin_circlet").then_some(a.id())
  }).collect();
  for p in players {
   let refresh=last.0==0 || !last.1.contains(&p.entity().id());
   for id in last.2.difference(&masks){
    let _=ch.send(h,p,&Mask{id:VarInt(*id as i32),active:VarInt(0)});
   }
   for id in &masks{
    if refresh || !last.2.contains(id){
     let _=ch.send(h,p,&Mask{id:VarInt(*id as i32),active:VarInt(1)});
    }
   }
  }
  last.1=present;last.2=masks;
 }
 fn render_player_post(&self,h:&dyn ClientHost,e:&mut RenderPlayerPostEvent<'_>){
  let m=e.player;
  let masked=if e.who.local{
    h.setting_bool("all").unwrap_or(false) || h.local_player().and_then(|p|h.living(p.entity()))
     .and_then(|b|b.equipment(h,EquipmentSlot::Head)).is_some_and(|q|q.item().id(h).ends_with(":paladin_circlet"))
  }else{VISIBLE.lock().is_ok_and(|ids|ids.contains(&m.id))};
  if !masked{return}
  let Some(head)=e.parts.and_then(|ps|ps.get(HumanoidPart::Head)).filter(|q|q.visible) else{return};
  let a=head.pose;let d=&mut *e.draw;
  d.push();d.translate([a.x/16.,1.5-a.y/16.,-a.z/16.]);
  d.rotate_about([0.,0.,1.],-a.z_rot.to_degrees(),[0.;3]);
  d.rotate_about([0.,1.,0.],-a.y_rot.to_degrees(),[0.;3]);
  d.rotate_about([1.,0.,0.],a.x_rot.to_degrees(),[0.;3]);
  d.translate([0.,-1.6/16.,0.]);
  let t=m.age;
  // Offset each player's blink and alternate a short blink with a paired one.
  let phase=(t+(m.id as u32%97) as f32).rem_euclid(257.);
  let blink=[0.,72.,168.,176.].into_iter().map(|start|phase-start)
   .find(|dt|*dt>=0. && *dt<4.5);
  let eye=if m.hurt_time>0{6}
   else if let Some(dt)=blink{if (1.0..2.9).contains(&dt){5}else{4}}
   else if m.head_yaw>25.{2}else if m.head_yaw< -25.{1}else if m.pitch< -18.{3}else{0};
  let mouth=if m.hurt_time>0{2}else if m.walk_speed>0.6{1}else{0};
  layer(d,tex::PALADIN_BASE,0.,0.,4.025);
  layer(d,tex::PALADIN_EYES[eye],0.,3.,4.045);
  layer(d,tex::PALADIN_MOUTHS[mouth],3.,6.,4.055);
  for &(dir,verts,rgb,bone) in mesh(){
   let bend=(t*0.12+bone as f32*0.33).sin()*(0.012+0.08*m.walk_speed);
   let points=if bone>=3{verts.map(|[x,y,z]|[x+bend*(bone-2) as f32*0.25,y,z])}else{verts};
   if dir<6{d.quad("block/white_concrete",points,[0.,0.,16.,16.],rgb);}
  }
  d.pop();
 }

}
