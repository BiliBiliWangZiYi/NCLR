use mod_api::{
    BlockEntityDrawContext, BlockUpdateFlags, EntityRef, EntityRenderState, EntityRenderer, GameMode,
    GameRuleValue, GoalSpec, Heightmap, Host, Identifier, ItemKey, LevelRandomHost, LevelRef,
    LivingIncomingDamageEvent,
    Registrar, RandomSource, ServerHost, SpawnLight, SpawnPlacementRule, SpawnPlacementType,
};
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock,Mutex,OnceLock};

pub const OAK: &str = "mocreatures_horizon:ent_oak";
pub const BIRCH: &str = "mocreatures_horizon:ent_birch";
pub const HEIGHT: f32 = 7.0;
pub const WIDTH: f32 = 1.4;
static AXES: OnceLock<Vec<ItemKey>> = OnceLock::new();
static RETALIATE: LazyLock<Mutex<HashMap<u32,u32>>> = LazyLock::new(Default::default);

pub fn is_ent(kind: &str) -> bool { matches!(kind,OAK | BIRCH) }

pub fn register(registrar: &mut dyn Registrar) {
    let _ = AXES.set(["wooden","stone","copper","iron","golden","diamond","netherite"].into_iter()
        .map(|metal| registrar.item_key(&format!("minecraft:{metal}_axe"))).collect());
    for name in ["ent_oak","ent_birch"] {
        registrar.declare_entity_attributes(name,"minecraft:zombie",vec![
            ("minecraft:max_health".into(),60.0),("minecraft:armor".into(),7.0),
            ("minecraft:attack_damage".into(),7.5),("minecraft:movement_speed".into(),0.25),
            ("minecraft:knockback_resistance".into(),1.0),("minecraft:scale".into(),7.0/1.95),
            ("minecraft:step_height".into(),2.0),("minecraft:spawn_reinforcements".into(),0.0),
        ]).expect("ent attributes");
        registrar.declare_spawn_placement(name,SpawnPlacementRule {
            placement:SpawnPlacementType::OnGround,heightmap:Heightmap::MotionBlockingNoLeaves,
            spawnable_on:Some("minecraft:animals_spawnable_on".into()),light:SpawnLight::Any,
            biome_tag:Some("mocreatures_horizon:ent_forests".into()),
        }).expect("ent woodland habitat");
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32) {
    let Some(body)=host.entity(id) else { return; };
    super::night_wolf::protect_from_template_sun(host,body);
    let Some(mob)=host.mob(body) else { return; };
    for goal in mob.goals(host).unwrap_or_default(){mob.remove_goal(host,goal.id);}
    for goal in mob.target_goals(host).unwrap_or_default(){mob.remove_target_goal(host,goal.id);}
    mob.add_goal(host,0,&GoalSpec::Float);
    mob.add_goal(host,3,&GoalSpec::MeleeAttack { speed:1.0,follow_unseen:false });
    mob.add_goal(host,5,&GoalSpec::Stroll { speed:0.85,interval:75,water_avoiding:None,swim:false,flying:false });
    mob.add_goal(host,6,&GoalSpec::LookAtPlayer { range:8.0,probability:0.02,only_horizontal:false,mobs:false,only:None });
}

pub fn leave(id: u32) {
    if let Ok(mut targets)=RETALIATE.lock(){targets.remove(&id);}
}

pub fn incoming(level: &dyn LevelRandomHost, event: &mut LivingIncomingDamageEvent<'_>) {
    if !is_ent(event.kind) || event.container.new_damage()<=0.0 { return; }
    let cause=event.source.damage_type.trim_start_matches("minecraft:");
    if matches!(cause,"generic_kill" | "out_of_world" | "in_fire" | "on_fire" | "lava" | "hot_floor" | "campfire") {
        return;
    }
    let armed = cause == "player_attack" && event.weapon.as_ref().is_some_and(|stack| {
        let axe_tag = Identifier::parse("minecraft:axes").ok().and_then(|id| level.tags().key(&id));
        axe_tag.and_then(|tag| level.tags().is_in_tag(stack.item(), tag)).unwrap_or(false)
            || AXES.get().is_some_and(|axes| axes.contains(&stack.item()))
    });
    if armed {
        if let Ok(source)=u32::try_from(event.source.causing) && source>0 && let Ok(mut targets)=RETALIATE.lock() {
            targets.insert(event.entity as u32,source);
        }
    } else {
        event.container.set_new_damage(0.0);
    }
}

pub(super) fn claimed_chunks(host: &dyn ServerHost, dimension: &str) -> Option<HashSet<[i32; 2]>> {
    let world = host.world_dir()?;
    let source = match std::fs::read_to_string(world.join("survival-chunk-claims.txt")) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(HashSet::new()),
        Err(_) => return None,
    };
    let mut lines = source.lines();
    if lines.next() != Some("horizon-survival-claims 1") {
        return None;
    }
    let mut chunks = HashSet::new();
    for line in lines {
        let words: Vec<_> = line.split_ascii_whitespace().collect();
        match words.as_slice() {
            ["claim", dim, x, z, owner] if owner.len() == 32 && u128::from_str_radix(owner, 16).is_ok() => {
                let chunk = [x.parse().ok()?, z.parse().ok()?];
                if *dim == dimension {
                    chunks.insert(chunk);
                }
            }
            ["trust", owner, player] if [owner, player].iter().all(|id|
                id.len() == 32 && u128::from_str_radix(id, 16).is_ok()) => {}
            _ => return None,
        }
    }
    Some(chunks)
}

fn plant(host:&mut dyn ServerHost,level:LevelRef,pos:[i32;3],kind:&str) {
    if !matches!(level.game_rule(host,"minecraft:mob_griefing"),Ok(Some(GameRuleValue::Bool(true)))){return;}
    let Some(dimension)=level.dimension().id(host) else{return;};
    let Some(claims) = claimed_chunks(host, &dimension) else { return; };
    let unclaimed = |x: i32, z: i32| !claims.contains(&[x.div_euclid(16), z.div_euclid(16)]);
    let [x,y,z]=pos;
    let flags=BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    let dirt=host.block_state_id("minecraft:dirt");
    let grass=host.block_state_id("minecraft:grass_block");
    let soil=[x,y-1,z];
    let ground=level.block_state(host,soil);
    if ground.is_some() && ground==dirt && unclaimed(x,z) {
        if let Some(grass)=grass { let _=level.set_block(host,soil,grass,flags); }
        return;
    }
    if ground.is_none() || ground!=grass{return;}
    let Some(air)=host.block_state_id("minecraft:air") else {return;};
    let roll=level.with_random(host, |r| r.next_int_bound(20).unwrap_or(0)).unwrap_or(0);
    let species=match roll {
        0..=7=>"minecraft:short_grass",8..=10=>"minecraft:poppy",11..=13=>"minecraft:dandelion",
        14..=16=>"minecraft:azure_bluet",17=>"minecraft:brown_mushroom",18=>"minecraft:red_mushroom",
        _ if kind==BIRCH=>"minecraft:birch_sapling",_=>"minecraft:oak_sapling",
    };
    let Some(new)=host.block_state_id(species)else{return;};
    let chance=if roll==19 {10}else{3};
    for dx in -1..=1 {
        for dz in -1..=1 {
            let [tx,tz]=[x+dx,z+dz];
            let at=[tx,y,tz];
            if level.block_state(host,at)!=Some(air) || level.block_state(host,[tx,y-1,tz])!=grass {continue;}
            if level.with_random(host, |r| r.next_int_bound(chance)==Ok(0))!=Some(true){continue;}
            if unclaimed(tx,tz){let _=level.set_block(host,at,new,flags);}
        }
    }
}

fn attract(host:&mut dyn ServerHost,ent:EntityRef,level:LevelRef,pos:[f64;3]) {
    let small=level.entities_in(host,[pos[0]-8.,pos[1]-3.,pos[2]-8.],[pos[0]+8.,pos[1]+3.,pos[2]+8.])
        .unwrap_or_default().into_iter().filter_map(|animal| {
            if animal==ent{return None;}
            let [lo,hi]=animal.bounding_box(host)?;
            if hi[0]-lo[0]>=0.60 || hi[1]-lo[1]>=0.60{return None;}
            let kind=animal.kind(host)?.id(host);
            if !matches!(kind.as_str(),"minecraft:rabbit" | "minecraft:chicken" | "minecraft:parrot" | "minecraft:cat")
                && !kind.strip_prefix("mocreatures_horizon:").is_some_and(|name|
                    ["bunny_","bird_","mouse_","duck","turtle"].iter().any(|prefix|name.starts_with(prefix)))
            {return None;}
            let living=host.living(animal)?;
            let mob=host.mob(animal)?;
            (living.alive(host)==Some(true) && living.owner(host).is_none() && mob.target(host).is_none()).then_some(mob)
        }).take(3).collect::<Vec<_>>();
    for mob in small {let _=mob.move_to(host,pos,1.0);}
}

pub fn tick(host:&mut dyn ServerHost,id:u32,kind:&str) {
    let Some(body)=host.entity(id) else{return;};
    let Some(mob)=host.mob(body) else{return;};
    let Some(living)=host.living(body) else{return;};
    if mob.no_ai(host)!=Some(false) || living.alive(host)!=Some(true){return;}
    let Some(level)=body.level(host)else{return;};
    let Some(time)=level.game_time(host)else{return;};
    let Some(pos)=body.position(host)else{return;};
    let phase=time+i64::from(id);
    if phase%5==0 {
        let attacker=RETALIATE.lock().ok().and_then(|mut map|map.remove(&id));
        if let Some(hit)=attacker
            && level.difficulty(host)!=Some("peaceful")
            && let Some(actor)=level.online_players(host).unwrap_or_default().into_iter()
                .find(|p|p.entity().id()==hit && matches!(p.game_mode(host),Some(GameMode::Survival | GameMode::Adventure)))
            && let Some(target)=host.living(actor.entity())
            && target.alive(host)==Some(true)
        {let _=mob.set_target(host,Some(target));}
    }
    if phase%500==0 && mob.target(host).is_none(){plant(host,level,pos.map(|v|v.floor() as i32),kind);}
    if phase%100==0{attract(host,body,level,pos);}
}

pub struct Renderer(pub bool);

impl EntityRenderer for Renderer {
    fn submit(&self,state:&EntityRenderState,draw:&mut dyn BlockEntityDrawContext)->Result<(),String>{
        let Some(living)=&state.living else{return Ok(());};
        let cube=super::color_box;
        let (trunk,shadow,canopy,leaf) = if self.0 {(0xc8bca3,0x575452,0x64744a,0x859957)}
            else {(0x77583e,0x4d382b,0x3e5a38,0x607e42)};
        let stride=(living.walk_animation_pos*0.6662).cos()*28.0*living.walk_animation_speed;
        draw.push();
        draw.rotate_about([0.,1.,0.],-living.body_rot,[0.;3]);
        // The stock renderer can report the template's scale before custom attributes sync.
        draw.scale([HEIGHT; 3]);
        if living.death_time>0.0{draw.rotate_about([0.,0.,1.],(living.death_time/20.).clamp(0.,1.)*90.,[0.,0.25,0.]);}
        cube(draw,[-0.082,0.33,-0.069],[0.082,0.76,0.07],trunk);
        cube(draw,[-0.046,0.34,0.066],[-0.028,0.70,0.072],shadow);
        cube(draw,[0.025,0.39,-0.071],[0.039,0.70,-0.067],shadow);
        for sign in [-1.0_f32,1.0]{
            let x=sign*0.060;
            draw.push();
            draw.rotate_about([1.,0.,0.],sign*stride,[x,0.41,0.]);
            cube(draw,[x-0.032,0.023,-0.041],[x+0.032,0.43,0.049],trunk);
            cube(draw,[x-0.043,0.,-0.042],[x+0.043,0.055,0.074],shadow);
            draw.pop();
            let x=sign*0.119;
            draw.push();
            draw.rotate_about([1.,0.,0.],-sign*stride,[x,0.70,0.]);
            cube(draw,[x-0.034,0.43,-0.043],[x+0.034,0.73,0.043],trunk);
            cube(draw,[x-0.034,0.37,-0.048],[x+0.034,0.51,0.073],shadow);
            cube(draw,[(sign*0.11).min(sign*0.21),0.68,-0.058],[(sign*0.11).max(sign*0.21),0.74,0.016],trunk);
            cube(draw,[sign*0.16-0.065,0.72,-0.075],[sign*0.16+0.065,0.84,0.055],canopy);
            draw.pop();
        }
        cube(draw,[-0.054,0.74,-0.050],[0.054,0.90,0.055],trunk);
        cube(draw,[-0.098,0.88,-0.070],[0.109,0.974,0.075],canopy);
        cube(draw,[-0.059,0.947,-0.062],[0.055,1.0,0.060],leaf);
        for x in [-0.029_f32,0.029]{cube(draw,[x-0.014,0.822,0.053],[x+0.014,0.853,0.061],0xcbaf54);}
        draw.pop();
        Ok(())
    }
}
