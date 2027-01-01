use mod_api::{
    AttachmentCodec, AttachmentType, BlockEntityDrawContext, EntityInteractEvent, EntityRef,
    EntityRenderState, EntityRenderer, EntitySizeEvent, GoalSpec, Hand, Heightmap, Holder, Host,
    HostBlockStates, HostSide, HostTransaction, Identifier, InteractionResult, ItemPart, ItemStack,
    LevelRef, RandomSource, Registrar, ServerHost, SpawnLight, SpawnPlacementRule,
    SpawnPlacementType, Tag, UseOnEvent,
};

pub const COATS: &[(&str,u32,u32)] = &[
    ("cream",0xd8bc91,0x876747),
    ("gray",0x979ba2,0x666774),
    ("black",0x36333b,0x574e59),
    ("calico",0xe2cdb7,0xaa632f),
    ("tuxedo",0x353139,0xeadfd0),
    ("white_black",0xddd6ca,0x393842),
    ("white",0xe9e4d5,0xc9bbb0),
    ("orange_tabby",0xca7e3b,0x7b4d30),
    ("cream_dark",0xcbad82,0x675044),
    ("gray_tabby",0x8f929e,0x4c4d55),
    ("yellow_tabby",0xcdaa58,0x8c6938),
];
pub const BEDS: &[(&str,u32)] = &[
    ("white",0xe3ddd3),
    ("orange",0xe58b39),
    ("magenta",0xbb52ab),
    ("light_blue",0x76b2d9),
    ("yellow",0xdcc551),
    ("lime",0x80b847),
    ("pink",0xdc8bae),
    ("gray",0x4e515b),
    ("light_gray",0x9e9ca2),
    ("cyan",0x438a99),
    ("purple",0x7444a5),
    ("blue",0x464eaa),
    ("brown",0x7c543d),
    ("green",0x676e3d),
    ("red",0xaf4946),
    ("black",0x30303b),
];
const LITTER: &str = "kitty_litter_box";
const FOOD: &str = "mocreatures_horizon:pet_food";
const BALL: &str = "mocreatures_horizon:wool_ball";
const MEDALLION: &str = "mocreatures_horizon:medallion";
const FISH: &[&str] = &["minecraft:cod","minecraft:salmon","minecraft:cooked_cod","minecraft:cooked_salmon"];

static FED: AttachmentType<i64> = number("kitty_fed");
static NEEDS_LITTER: AttachmentType<i64> = number("kitty_litter_due");
static MATCH_READY: AttachmentType<i64> = number("kitty_courtship");
static KITTENS_AT: AttachmentType<i64> = number("kitty_birth");
static FURNITURE: AttachmentType<i64> = number("kitty_furniture_contents");

const fn number(name: &'static str) -> AttachmentType<i64> {
    AttachmentType {
        namespace: "mocreatures_horizon", name, default: || 0,
        codec: Some(AttachmentCodec {
            encode: |v| Ok([("value".into(),Tag::Long(*v))].into()),
            decode: |data| match data.get(&"value".into()) {
                Some(Tag::Long(v)) => Ok(*v),
                _ => Err(mod_api::AttachmentError::Decode),
            },
        }),
        copy_on_death:false,sync:false,
    }
}

fn state(host:&mut dyn ServerHost, id:u32, key:&AttachmentType<i64>)->i64 {
    key.get_existing(host,Holder::Entity(id)).ok().flatten().unwrap_or(0)
}

pub fn kitty(id:&str)->bool {
    id.strip_prefix("mocreatures_horizon:kitty_").is_some_and(|coat| COATS.iter().any(|row|row.0==coat))
}

pub fn furniture(id:&str)->Option<&str> {
    let path=id.strip_prefix("mocreatures_horizon:placed_")?;
    (path==LITTER || path.strip_prefix("kitty_bed_").is_some_and(|color|
        BEDS.iter().any(|row| row.0==color))).then_some(path)
}

pub fn register(registrar:&mut dyn Registrar) {
    for (coat,_,_) in COATS {
        let name=format!("kitty_{coat}");
        registrar.declare_entity_attributes(&name,"minecraft:cat",vec![
            ("minecraft:max_health".into(),10.0),("minecraft:movement_speed".into(),0.25),
            ("minecraft:scale".into(),0.8/0.70),
        ]).expect("kitty attributes");
        registrar.declare_spawn_placement(&name,SpawnPlacementRule {
            placement:SpawnPlacementType::OnGround,heightmap:Heightmap::MotionBlockingNoLeaves,
            spawnable_on:None,light:SpawnLight::Bright,
            biome_tag:Some("mocreatures_horizon:kitty_habitat".into()),
        }).expect("kitty placement");
    }
    for item in BEDS.iter().map(|(color,_)|format!("kitty_bed_{color}")).chain([LITTER.into()]) {
        registrar.declare_entity_attributes(&format!("placed_{item}"),"minecraft:cat",vec![
            ("minecraft:max_health".into(),1.0),("minecraft:scale".into(),0.2),
        ]).expect("kitty furniture attributes");
        let key=registrar.item_key(&format!("mocreatures_horizon:{item}"));
        registrar.item_part(key,PlaceFurniture(item));
    }
}

struct PlaceFurniture(String);

#[mod_api::horizon_part]
impl ItemPart for PlaceFurniture {
    fn use_on(&self,side:HostSide<'_>,event:&mut UseOnEvent<'_>)->Option<InteractionResult>{
        if event.face != [0,1,0] {return None;}
        let HostSide::Server(host)=side else{return Some(InteractionResult::Success);};
        let player=host.player(event.player)?;
        let level=player.entity().level(host)?;
        let [x,y,z]=event.pos;
        let floor=level.block_state(host,event.pos)?;
        let air=host.block_state_id("minecraft:air")?;
        if host.block_states().is_solid_render(floor)!=Some(true)
            || level.block_state(host,[x,y+1,z])!=Some(air) {return Some(InteractionResult::Fail);}
        let at=[x as f64+0.5,y as f64+1.0,z as f64+0.5];
        if level.entities_in(host,[at[0]-0.45,at[1],at[2]-0.45],[at[0]+0.45,at[1]+0.3,at[2]+0.45])
            .unwrap_or_default().iter().any(|entity| entity.kind(host).is_some_and(|key| furniture(&key.id(host)).is_some()))
        {return Some(InteractionResult::Fail);}
        let dimension=level.dimension().id(host)?;
        let entity=format!("mocreatures_horizon:placed_{}",self.0);
        let owner=owner_tag(player.uuid());
        host.transaction(|host,_|{
            host.summon(&dimension,&entity,at,[("NoAI".into(),Tag::Byte(1)),
                ("PersistenceRequired".into(),Tag::Byte(1)),("Owner".into(),owner)].into()).ok_or(())?;
            super::eggs::spend_one(host,player,event.hand,event.stack)
        }).ok()?;
        Some(InteractionResult::SuccessServer)
    }
}

fn owner_tag(uuid:u128)->Tag {
    Tag::IntArray([96,64,32,0].map(|shift|(uuid>>shift) as i32).to_vec())
}

pub fn join(host:&mut dyn ServerHost,id:u32){
    let Some(body)=host.entity(id)else{return;};
    let Some(mob)=host.mob(body)else{return;};
    for goal in mob.goals(host).unwrap_or_default(){mob.remove_goal(host,goal.id);}
    for goal in mob.target_goals(host).unwrap_or_default(){mob.remove_target_goal(host,goal.id);}
    mob.add_goal(host,0,&GoalSpec::Float);
    mob.add_goal(host,5,&GoalSpec::Stroll{speed:0.65,interval:85,water_avoiding:None,swim:false,flying:false});
    mob.add_goal(host,6,&GoalSpec::LookAtPlayer{range:6.0,probability:0.02,only_horizontal:false,mobs:false,only:None});
}

fn held(side:&HostSide<'_>,event:&EntityInteractEvent<'_>)->Option<String>{
    event.stack.map(|stack|match side{
        HostSide::Server(host)=>stack.item().id(&**host),
        HostSide::Client(host)=>stack.item().id(&**host),
    })
}

fn make_stack(host:&dyn Host,id:&str)->Option<ItemStack>{
    let key=host.item_key(&Identifier::parse(id).ok()?)?;
    ItemStack::new(key,1)
}

fn furniture_interact(side:&mut HostSide<'_>,event:&EntityInteractEvent<'_>,path:&str)->Option<InteractionResult>{
    let item=held(side,event);
    let litter=path==LITTER;
    let change=match (litter,item.as_deref()){
        (true,Some("minecraft:sand" | "minecraft:red_sand"))=>Some(0),
        (false,Some(FOOD))=>Some(1),
        (false,Some("minecraft:milk_bucket"))=>Some(2),
        _=>None,
    };
    if change.is_none() && item.is_some(){return Some(InteractionResult::Consume);}
    let HostSide::Server(host)=side else{return Some(InteractionResult::Success);};
    let body=host.entity(event.entity as u32)?;
    let player=host.players().acting_player()?;
    if host.living(body)?.owner(&**host).is_some_and(|uuid|uuid!=player.uuid()){return Some(InteractionResult::Consume);}
    let key=Holder::Entity(body.id());
    let contents=state(*host,body.id(),&FURNITURE);
    if let Some(value)=change {
        if (!litter && contents!=0) || (litter && contents==0){return Some(InteractionResult::Consume);}
        let stack=event.stack?;
        let bucket=(value==2 && player.is_creative(&**host)!=Some(true))
            .then(||make_stack(&**host,"minecraft:bucket")).flatten();
        host.transaction(|host,_|{
            super::eggs::spend_one(host,player,event.hand,stack)?;
            if let Some(bucket)=bucket {
                let slot=player.selected_slot(host).ok_or(())? as u32;
                player.set_inventory_slot(host,slot,Some(bucket)).map_err(|_| ())?;
            }
            FURNITURE.set(host,key,value).map_err(|_| ())
        }).ok()?;
    }else{
        if player.entity().is_crouching(&**host)!=Some(true){return Some(InteractionResult::Consume);}
        let level=body.level(&**host)?;
        let [x,y,z]=body.position(&**host)?;
        let pickup=make_stack(&**host,&format!("mocreatures_horizon:{path}"))?;
        let spare=if !litter {match contents {
            1=>make_stack(&**host,FOOD),2=>make_stack(&**host,"minecraft:milk_bucket"),_=>None,
        }}else{None};
        host.transaction(|host,_|{
            level.spawn_item(host,x,y+0.25,z,pickup,5).map_err(|_|())?.ok_or(())?;
            if let Some(stack)=spare {level.spawn_item(host,x,y+0.25,z,stack,5).map_err(|_|())?.ok_or(())?;}
            body.discard(host).then_some(()).ok_or(())
        }).ok()?;
    }
    Some(InteractionResult::SuccessServer)
}

pub fn interact(side:&mut HostSide<'_>,event:&EntityInteractEvent<'_>)->Option<InteractionResult>{
    if event.hand!=Hand::Main{return None;}
    if let Some(path)=furniture(event.kind){return furniture_interact(side,event,path);}
    let item=held(side,event);
    if item.as_deref()==Some("minecraft:name_tag"){return None;}
    let HostSide::Server(host)=side else{return Some(InteractionResult::Success);};
    let body=host.entity(event.entity as u32)?;
    let actor=host.players().acting_player()?;
    let living=host.living(body)?;
    let owner=living.owner(&**host);
    let key=Holder::Entity(body.id());
    if item.as_deref()==Some(MEDALLION) && owner.is_none() && state(*host,body.id(),&FED)>0{
        host.transaction(|host,_|{
            super::eggs::spend_one(host,actor,event.hand,event.stack.ok_or(())?)?;
            if !body.merge_nbt(host,[("Owner".into(),owner_tag(actor.uuid())),("PersistenceRequired".into(),Tag::Byte(1))].into()){
                return Err(());
            }
            let _=living.set_health(host,10.0);
            FED.remove(host,key).map_err(|_|())?;
            Ok(())
        }).ok()?;
        return Some(InteractionResult::SuccessServer);
    }
    if owner!=Some(actor.uuid()){return Some(InteractionResult::Consume);}
    let level=body.level(&**host)?;
    let now=level.game_time(&**host)?;
    match item.as_deref(){
        Some("mocreatures_horizon:whip")=>{
            let sitting=body.nbt(*host).is_some_and(|data|matches!(data.get(&"Sitting".into()),Some(Tag::Byte(1))));
            let _=body.merge_nbt(*host,[("Sitting".into(),Tag::Byte(i8::from(!sitting)))].into());
        }
        Some(id) if FISH.contains(&id) || id==FOOD=>{
            let stack=event.stack?;
            host.transaction(|host,_|{
                super::eggs::spend_one(host,actor,event.hand,stack)?;
                let _=living.set_health(host,10.0);
                NEEDS_LITTER.set(host,key,now+80).map_err(|_|())?;
                if FISH.contains(&id) && living.baby(host)==Some(false)
                    && state(host,body.id(),&MATCH_READY).unsigned_abs()<=now as u64{
                    MATCH_READY.set(host,key,now+2000).map_err(|_|())?;
                }
                Ok::<(),()>(())
            }).ok()?;
        }
        Some(BALL)=>{
            let [x,y,z]=body.position(&**host)?;
            let ball=make_stack(&**host,BALL)?;
            host.transaction(|host,_|{
                super::eggs::spend_one(host,actor,event.hand,event.stack.ok_or(())?)?;
                level.spawn_item(host,x+0.7,y+0.3,z+0.3,ball,35).map_err(|_|())?.ok_or(())?;
                Ok::<(),()>(())
            }).ok()?;
        }
        None | Some("minecraft:lead")=>{
            if !super::carried_pet::begin(body,actor.entity(),true){return Some(InteractionResult::Consume);}
        }
        _=>return Some(InteractionResult::Consume),
    }
    Some(InteractionResult::SuccessServer)
}

fn supplies(host:&mut dyn ServerHost,level:LevelRef,at:[f64;3],litter:bool,needs_content:bool)
    ->Option<(EntityRef,[f64;3],f64)>{
    let objects=level.entities_in(host,[at[0]-16.,at[1]-4.,at[2]-16.],[at[0]+16.,at[1]+4.,at[2]+16.])?;
    objects.into_iter().filter_map(|body|{
        let kind=body.kind(host)?.id(host);
        let path=furniture(&kind)?;
        let is_litter=path==LITTER;
        if is_litter!=litter{return None;}
        let pos=body.position(host)?;
        let d=body.distance_to_sqr(host,at)?;
        let value=state(host,body.id(),&FURNITURE);
        let valid=if litter{value==0}else{!needs_content||value!=0};
        (valid && level.line_of_sight(host,[at[0],at[1]+0.42,at[2]],[pos[0],pos[1]+0.10,pos[2]])==Some(true))
            .then_some((body,pos,d))
    }).min_by(|a,b|a.2.total_cmp(&b.2))
}

fn seek_items(host:&mut dyn ServerHost,body:EntityRef,level:LevelRef,at:[f64;3],wild:bool){
    let Some(mob)=host.mob(body)else{return;};
    let found=level.entities_in(host,at.map(|v|v-10.),at.map(|v|v+10.)).unwrap_or_default()
        .into_iter().filter_map(|entity|{
            let item=host.item_entity(entity)?;
            let stack=item.stack(host)?;
            let name=stack.item().id(host);
            let diff=entity.distance_to_sqr(host,at)?;
            let pos=entity.position(host)?;
            let valid=if wild{matches!(name.as_str(),"minecraft:cooked_cod" | "minecraft:cooked_salmon")}else{name==BALL};
            (valid && diff<=100. && level.line_of_sight(host,[at[0],at[1]+0.4,at[2]],pos)==Some(true))
                .then_some((entity,item,stack,pos,diff))
        }).min_by(|a,b|a.4.total_cmp(&b.4));
    let Some((entity,item,stack,pos,diff))=found else{return;};
    if diff>2.25{let _=mob.move_to(host,pos,0.85);return;}
    if !wild {
        let dx=pos[0]-at[0];
        let dz=pos[2]-at[2];
        let _=entity.set_velocity(host,[dx*0.18,0.12,dz*0.18]);
        return;
    }
    let _=host.transaction(|host,_|{
        let ate=if let Some(rest)=stack.shrink(1){item.set_stack(host,rest).map_err(|_|())?}else{entity.discard(host)};
        if !ate{return Err(());}
        FED.set(host,Holder::Entity(body.id()),1).map_err(|_|())
    });
}

pub fn tick(host:&mut dyn ServerHost,body:EntityRef)->bool{
    if super::carried_pet::tick(host,body){return true;}
    let Some(mob)=host.mob(body)else{return false;};
    let Some(living)=host.living(body)else{return false;};
    if mob.no_ai(host)!=Some(false)||living.alive(host)!=Some(true){return false;}
    let Some(level)=body.level(host)else{return false;};
    let Some(now)=level.game_time(host)else{return false;};
    if (now+i64::from(body.id()))%20!=0{return false;}
    let Some(pos)=body.position(host)else{return false;};
    let key=Holder::Entity(body.id());
    if living.owner(host).is_none(){
        if state(host,body.id(),&FED)==0{seek_items(host,body,level,pos,true);}
        return false;
    }
    if body.nbt(host).is_some_and(|data|matches!(data.get(&"Sitting".into()),Some(Tag::Byte(1)))){
        let _=mob.stop(host);
        return false;
    }
    let due=state(host,body.id(),&NEEDS_LITTER);
    if due!=0 && now>=due {
        if let Some((tray,at,range))=supplies(host,level,pos,true,false){
            if range>2.25{let _=mob.move_to(host,at,0.85);}
            else if FURNITURE.set(host,Holder::Entity(tray.id()),1).is_ok(){let _=NEEDS_LITTER.remove(host,key);}
            return false;
        }
    }else if due==0 {
        if let Some((bed,at,range))=supplies(host,level,pos,false,true){
            if range>2.25{let _=mob.move_to(host,at,0.85);}
            else if FURNITURE.remove(host,Holder::Entity(bed.id())).is_ok(){
                let _=living.set_health(host,10.0);
                let _=NEEDS_LITTER.set(host,key,now+80);
            }
            return false;
        }
    }
    breed(host,body,level,pos,now);
    seek_items(host,body,level,pos,false);
    false
}

fn breed(host:&mut dyn ServerHost,body:EntityRef,level:LevelRef,pos:[f64;3],now:i64){
    let key=Holder::Entity(body.id());
    let pending=state(host,body.id(),&KITTENS_AT);
    if pending!=0 {
        if now<pending{return;}
        let Some((_,at,range))=supplies(host,level,pos,false,false)else{return;};
        if range>2.25 {
            if let Some(mob)=host.mob(body){let _=mob.move_to(host,at,0.85);}
            return;
        }
        let Some(dimension)=level.dimension().id(host)else{return;};
        let Some(species)=body.kind(host).map(|key|key.id(host))else{return;};
        let count=level.with_random(host,|r|r.next_int_bound(3).unwrap_or(0)+1).unwrap_or(1);
        let _=host.transaction(|host,_|{
            for i in 0..count {
                let offset=0.3+f64::from(i)*0.35;
                host.summon(&dimension,&species,[at[0]+offset,at[1],at[2]+0.7],
                    [("Age".into(),Tag::Int(-24000)),("PersistenceRequired".into(),Tag::Byte(1))].into()).ok_or(())?;
            }
            KITTENS_AT.remove(host,key).map_err(|_|())?;
            Ok::<(),()>(())
        });
        return;
    }
    if state(host,body.id(),&MATCH_READY)<=now{return;}
    let other=level.entities_in(host,pos.map(|v|v-5.),pos.map(|v|v+5.)).unwrap_or_default()
        .into_iter().filter(|entity|entity.id()>body.id()).find(|entity|{
            entity.kind(host).is_some_and(|key|kitty(&key.id(host))) && entity.distance_to_sqr(host,pos).is_some_and(|d|d<=25.)
                && state(host,entity.id(),&MATCH_READY)>now
        });
    let Some(other)=other else{return;};
    let _=host.transaction(|host,_|{
        KITTENS_AT.set(host,key,now+1500).map_err(|_|())?;
        MATCH_READY.set(host,key,-(now+6000)).map_err(|_|())?;
        MATCH_READY.set(host,Holder::Entity(other.id()),-(now+6000)).map_err(|_|())
    });
}

pub fn size(host:&dyn Host,event:&mut EntitySizeEvent<'_>){
    let Some(kind)=event.entity.kind(host).map(|key|key.id(host))else{return;};
    if furniture(&kind).is_some(){*event.size=[1.0,0.15,0.09];}
    else if kitty(&kind){
        let ratio=if event.size[1]<0.5 {0.5}else{1.0};
        *event.size=[0.8*ratio,0.8*ratio,0.64*ratio];
    }
}

pub struct KittyRenderer(pub u32,pub u32);

impl EntityRenderer for KittyRenderer{
    fn submit(&self,state:&EntityRenderState,draw:&mut dyn BlockEntityDrawContext)->Result<(),String>{
        let Some(living)=&state.living else{return Ok(());};
        let fur=self.0;
        let patch=self.1;
        let cube=super::color_box;
        draw.push();
        draw.rotate_about([0.,1.,0.],-living.body_rot,[0.;3]);
        draw.scale([0.8*living.age_scale;3]);
        if living.death_time>0.{draw.rotate_about([0.,0.,1.],(living.death_time/20.).clamp(0.,1.)*90.,[0.,0.25,0.]);}
        cube(draw,[-0.22,0.36,-0.48],[0.22,0.70,0.29],fur);
        cube(draw,[-0.17,0.36,-0.02],[0.17,0.46,0.29],patch);
        for s in [-1.0_f32,1.]{
            for row in [-1.0_f32,1.]{
                let x=s*0.145;
                let z=row*0.25-0.08;
                let walk=(living.walk_animation_pos*0.6662).cos()*35.*s*row*living.walk_animation_speed;
                draw.push();
                draw.rotate_about([1.,0.,0.],walk,[x,0.5,z]);
                cube(draw,[x-0.058,0.,z-0.072],[x+0.058,0.49,z+0.071],fur);
                cube(draw,[x-0.065,0.,z-0.061],[x+0.065,0.11,z+0.096],patch);
                draw.pop();
            }
        }
        draw.push();
        draw.rotate_about([0.,0.,1.],(state.age*0.12).sin()*17.,[0.,0.59,-0.47]);
        cube(draw,[-0.046,0.57,-0.78],[0.046,0.67,-0.468],patch);
        cube(draw,[-0.052,0.63,-0.84],[0.052,0.85,-0.742],fur);
        draw.pop();
        draw.rotate_about([0.,1.,0.],-living.y_rot,[0.,0.62,0.27]);
        draw.rotate_about([1.,0.,0.],living.x_rot,[0.,0.62,0.27]);
        cube(draw,[-0.177,0.5,0.24],[0.177,0.868,0.56],fur);
        cube(draw,[-0.116,0.525,0.55],[0.116,0.655,0.66],0xe1c9b5);
        cube(draw,[-0.045,0.637,0.651],[0.045,0.674,0.674],0x986675);
        for x in [-0.117_f32,0.117]{
            cube(draw,[x-0.055,0.821,0.28],[x+0.055,1.0,0.41],patch);
            cube(draw,[x-0.035,0.704,0.551],[x+0.035,0.749,0.576],0xb5c375);
        }
        draw.pop();
        Ok(())
    }
}

pub struct FurnitureRenderer(pub u32,pub bool);

impl EntityRenderer for FurnitureRenderer{
    fn submit(&self,state:&EntityRenderState,draw:&mut dyn BlockEntityDrawContext)->Result<(),String>{
        let cube=super::color_box;
        draw.push();
        draw.rotate_about([0.,1.,0.],-state.yaw,[0.;3]);
        let trim=if self.1{0x7e6551}else{0x765238};
        cube(draw,[-0.47,0.02,-0.47],[0.47,0.087,0.47],trim);
        cube(draw,[-0.415,0.085,-0.415],[0.415,0.116,0.415],self.0);
        for x in [-0.45_f32,0.45]{cube(draw,[x-0.032,0.060,-0.47],[x+0.032,0.15,0.47],trim);}
        cube(draw,[-0.47,0.06,-0.47],[0.47,0.15,-0.407],trim);
        if self.1{cube(draw,[-0.47,0.06,0.407],[0.47,0.15,0.47],trim);}
        draw.pop();
        Ok(())
    }
}
