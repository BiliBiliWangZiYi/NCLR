use super::{Game,BlockEntityDraw,sd_items as data};
use horizon_client::{containers::ModBlockEntity, items::ItemStack, text::Text};
use horizon_core::nbt::Tag;
use storagedrawers::engine as sd;
type Pos=[i32;3];
fn kind(block:&str)->&str{block.strip_prefix("storagedrawers:").unwrap_or("")}
fn drawer(block:&str)->bool{kind(block).contains("drawers_")}
fn slots(block:&str)->usize{block.rsplit('_').next().and_then(|s|s.parse().ok()).filter(|n|[1,2,3,4].contains(n)).unwrap_or(1)}
fn group(entity:&ModBlockEntity)->Result<sd::Group,()>{
    let Some(Tag::ByteArray(bytes))=entity.nbt.get(&"sd_state".into())else{return Err(())};
    sd::codec::decode(bytes).map_err(|_|())
}
pub(super) fn block_property(game:&Game<'_>,pos:Pos,key:&str)->Option<String>{
    let state=game.world.block(pos[0],pos[1],pos[2]);
    game.pack.assets.registry.state(state)?.properties.get(key).cloned()
}
fn facing(game:&Game<'_>,pos:Pos)->&'static str{
    match block_property(game,pos,"facing").as_deref(){Some("east")=>"east",Some("south")=>"south",Some("west")=>"west",_=>"north"}
}
pub fn stack(item:&sd::ItemKey,count:u64)->Option<ItemStack>{
    let mut s=if item.components.is_empty(){ItemStack::new(&item.id,1)}else{
        let (tag,n)=horizon_core::nbt::parse_snbt(&item.components).ok()?;
        if n!=item.components.len(){return None;}horizon_items::item_nbt::item_from_nbt(&tag)?
    };s.count=u32::try_from(count).ok()?;Some(s)
}
pub fn render(game:&Game<'_>,pos:Pos,block:&str,m:&ModBlockEntity,draw:&mut BlockEntityDraw){
    if !block.starts_with("storagedrawers:"){return;}
    super::sd_appearance::render(game,pos,block,m,draw);
    if !drawer(block){return;}let Ok(g)=group(m)else{return;};
    let Some([icons, counts, indicators, bases]) =
        super::sd_geometry::drawer_areas(block, g.half, g.compact.is_some(), g.drawers.len())
    else { return; };
    let Some(player)=game.player.as_ref()else{return;};
    let player_pos=[player.position.x,player.position.y,player.position.z];
    let behind=match facing(game,pos){"north"=>player_pos[2].floor()>pos[2]as f64,"south"=>player_pos[2].floor()<pos[2]as f64,
        "west"=>player_pos[0].floor()>pos[0]as f64,_=>player_pos[0].floor()<pos[0]as f64};
    if behind{return;}
    let distance=player_pos.iter().enumerate().map(|(i,v)|(v-(pos[i]as f64+0.5)).powi(2)).sum::<f64>().sqrt();
    let labels=sd::config::distance("label_render_distance",20.);
    if labels>0.&&distance>labels{return;}
    let quantity=sd::config::distance("quantity_render_distance",10.);
    let fade=sd::config::distance("quantity_fade_distance",20.);
    let alpha=if fade==0.||distance>fade{(1.-((distance-4.)/6.)).max(0.05)}else{1.};
    let offset=match facing(game,pos){"east"=>[1,0,0],"south"=>[0,0,1],"west"=>[-1,0,0],_=>[0,0,-1]};
    draw.light=horizon_client::block_entity_render::vertex_light(game.world.light(pos[0]+offset[0],pos[1],pos[2]+offset[2]));
    let minimum=if g.has(sd::Upgrade::Illumination){sd::config::uint("illumination_level",13,0,15)*16}
        else{sd::config::uint("minimum_illumination_level",1,0,15)*16}as u32;
    draw.light=(draw.light&0xFF)|((draw.light>>8).max(minimum)<<8);
    draw.push();draw.translate([0.5,0.,0.5]);
    let angle=match facing(game,pos){"south"=>0.,"east"=>90.,"west"=>270.,_=>180.};
    draw.rotate_about([0.,1.,0.],angle,[0.,0.,0.]);
    draw.translate([-0.5,0.,if g.half{-0.06}else{0.44}]);
    let compact=kind(block).contains("compacting");
    for slot in 0..g.drawers.len(){
        let Some(i)=g.item(slot)else{continue;};let Some(s)=stack(i,1)else{continue;};
        if !g.attributes.shrouded{
            let [from,to]=icons[slot];
            draw.push();draw.translate([(from[0]+to[0])/32.,(from[1]+to[1])/32.,0.]);
            draw.scale([(to[0]-from[0])/16.,(to[1]-from[1])/16.,0.001]);
            draw_label_item(game,draw,&s,angle);draw.pop();
            if g.attributes.quantified&&g.count(slot)>0&&(quantity==0.||distance<quantity){
                let text=count_text(g.count(slot));let [from,to]=counts[slot];
                draw.push();draw.translate([(from[0]+to[0])/32.,to[1]/16.,0.008]);draw.scale([1./128.,-1./128.,1./128.]);
                let width=game.native_draw_text_width(draw,&Text::literal(text.clone()));
                let start=draw.vertices_mut().len();
                game.native_draw_text(draw,&Text::literal(text),[-width/2.,0.],0xFFFFFF,false,None);
                if alpha<1.{for v in &mut draw.vertices_mut()[start..]{v.color=(v.color&0xFFFFFF)|((alpha*255.)as u32)<<24;
                    v.layer|=horizon_client::gfx::TRANSLUCENT_ITEM_OVERLAY;}}
                draw.pop();
            }
        }
        if g.has(sd::Upgrade::FillLevel)&&(!compact||slot==0){
            let cap=g.capacity(slot,i);let ratio=if cap>0{(g.count(slot)as f32/cap as f32).min(1.)}else{0.};
            let [a,b]=indicators[slot];let [_,base]=bases[slot];
            let end=[if b[0]>base[0]{a[0]+(b[0]-base[0])*ratio}else{b[0]},
                if b[1]>base[1]{a[1]+(b[1]-base[1])*ratio}else{b[1]}];
            let variant=if compact{if slots(block)==2{"comp2"}else{"comp"}}else{match slots(block){2=>"2",4=>"4",_=>"1"}};
            // Original on/off indicator textures cover the complete face; crop their active region.
            if end[0]>a[0]&&end[1]>a[1]{face_quad(game,draw,&format!("storagedrawers:block/indicator/indicator_{variant}_on"),[a[0],a[1],end[0],end[1]],0.005);}
        }
    }
    draw.pop();
}
// Java's renderer flattens the position matrix without flattening the normal
// matrix, then adjusts the normals for GUI models. World item drawing alone
// uses the inverse transpose of the flattened pose and washes out face shading.
fn draw_label_item(game:&Game<'_>,draw:&mut BlockEntityDraw,item:&ItemStack,angle:f32){
    use glam::{EulerRot,Mat3,Quat};
    use horizon_client::item_render::{ItemQuad,ItemSink,LayerGeometry,WorldSink};
    use horizon_assets::item_model::DisplayContext;
    struct LabelSink<'a>{inner:WorldSink<'a>,normals:Mat3}
    impl ItemSink for LabelSink<'_>{
        fn quad(&mut self,mut quad:ItemQuad){
            quad.normal=(self.normals*quad.normal).normalize_or_zero();self.inner.quad(quad);
        }
    }
    let mut state=game.resolve_item(item,DisplayContext::Gui,None,0);
    if state.is_empty(){return;}
    let three_d=state.uses_block_light();
    // ItemRenderer uses FIXED for custom/special model renderers in the Java port.
    if state.layers.iter().any(|l|matches!(&l.geometry,LayerGeometry::Special{..})){
        state=game.resolve_item(item,DisplayContext::Fixed,None,0);
    }
    let rotation=if three_d{
        // Alignment Y rotation and its inverse cancel for a 3D item label.
        Mat3::from_quat(Quat::from_euler(EulerRot::YXZ,0.36,-0.36,-0.014))
    }else{
        Mat3::from_rotation_y(angle.to_radians())*Mat3::from_rotation_x(-std::f32::consts::FRAC_PI_4)
    };
    // Undo only the label pose's normal transform, retaining each item's own
    // display/local transform, its component tints, foil and material emission.
    let pose=draw.pose();let normals=rotation*Mat3::from_mat4(pose).transpose();
    let block=((draw.light>>8)&0xFF).max(u32::from(state.hdr_light)*16);
    let light=(draw.light&!0xFF00)|(block<<8);
    let inner=WorldSink{out:draw.vertices_mut(),light,
        lights:(state.hdr_light==0).then(||horizon_client::block_entity_render::diffuse_lights(game.nether_lighting())),
        glint:game.glint(),tier:state.hdr_tier};
    let mut sink=LabelSink{inner,normals};
    state.submit(&game.pack.item_renderer,&game.gui.atlas.sprites,&game.item_host(),pose,&mut sink);
}
fn face_quad(game:&Game<'_>,draw:&mut BlockEntityDraw,sprite:&str,area:[f32;4],z:f32){
    let [x1,y1,x2,y2]=area;let corners=[[x1/16.,y2/16.,z],[x1/16.,y1/16.,z],[x2/16.,y1/16.,z],[x2/16.,y2/16.,z]];
    game.native_draw_quad(draw,sprite,corners,[x1,16.-y2,x2,16.-y1],0xFFFFFF);
}
fn count_text(n:u64)->String{
    if n>=1_000_000_000{format!("{:.1}G",n as f64/1e9)}else if n>=100_000_000{format!("{:.0}M",n as f64/1e6)}
    else if n>=1_000_000{format!("{:.1}M",n as f64/1e6)}else if n>=100_000{format!("{:.0}K",n as f64/1e3)}
    else if n>=10_000{format!("{:.1}K",n as f64/1e3)}else{n.to_string()}
}

fn supports_front(item:&str)->bool{!item.ends_with("_trim")&&!item.ends_with("controller_io")}
fn result(v:&[Option<ItemStack>])->Option<ItemStack>{
    let target=v[0].as_ref()?;let side=v[1].as_ref()?;let front=if supports_front(&target.item){v[3].as_ref()}else{None};
    let mut out=data::make_frame(target,side,v[2].as_ref(),front)?;
    out.count=[Some(target),Some(side),v[2].as_ref(),front].into_iter().flatten().map(|s|s.count).min()?;
    (out.count>0).then_some(out)
}
pub(super) fn render_table(game:&Game<'_>,p:Pos,m:&ModBlockEntity,draw:&mut BlockEntityDraw){
    if block_property(game,p,"part").as_deref()!=Some("right"){return;}
    let mut v=vec![None;4];
    if let Some(Tag::List(inputs))=m.nbt.get(&"sd_frame_inputs".into()){
        for input in inputs{
            let Some(Tag::Int(index))=input.get("Slot")else{continue};
            let Some(slot)=v.get_mut(*index as usize)else{continue};
            *slot=input.get("Item").and_then(horizon_items::item_nbt::item_from_nbt);
        }
    }else if let Some(Tag::List(items))=m.nbt.get(&"sd_table_items".into()){
        for (slot,item) in v.iter_mut().zip(items){*slot=horizon_items::item_nbt::item_from_nbt(item);}
    }
    if v.len()<4{return;}
    let facing=block_property(game,p,"facing").unwrap_or_default();
    let (angle,offset)=match facing.as_str(){"north"=>(180.,[-0.5,0.8,0.]),"east"=>(90.,[-0.5,0.8,1.]),"west"=>(270.,[0.5,0.8,0.]),_=>(0.,[0.5,0.8,1.])};
    let output=result(&v);
    for (item,scale,at) in [(v[1].as_ref(),1.,[1.15,0.15,-0.275]),(v[2].as_ref(),1.,[-0.15,0.15,-0.275]),(v[3].as_ref(),1.,[1.15,0.15,-0.725]),(output.as_ref(),1.6,[0.5,0.1,-0.5])]{
        if let Some(item)=item{draw.push();draw.rotate_about([0.,1.,0.],angle,[0.,0.,0.]);draw.translate(offset);draw.translate(at);draw.scale([scale;3]);game.native_draw_item(draw,item,horizon_assets::item_model::DisplayContext::Ground,None,0);draw.pop();}
    }
}

