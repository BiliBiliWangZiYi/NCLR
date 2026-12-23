use mod_api::{
    BlockEntityDrawContext, ClientHost, ClientTickPreEvent, EntityInteractEvent, EntityRenderLayer,
    EntityRenderState, Flow, Hand, Hooks, HostSide, Identifier, InteractionResult, LayerTarget,
    PartOverride, PosedParts, RegistrationContext, ScreenMouseButtonPressedPreEvent,
    ScreenRenderPostEvent, Text,
    entity_skins::{
        EntitySkins, SkinIdentity,
        local_pack::picker::{Picker, reload_selected},
        ysm::{Effect, Inputs},
    },
};
use std::sync::{Arc, Mutex};
const ID: &str = "ysm_lab";
const FOX: &str = "minecraft:fox";
const AUTO: &[&str] = &["@auto"];
// A local test profile. Only UUIDs and pack IDs are stored, never world data.
const PROFILE: &str = "fox_lab";
fn key() -> Identifier {
    Identifier::from_parts(ID, "fox").unwrap()
}
struct Cue {
    uuid: u128,
    id: u32,
    yaw: f32,
    pose: Vec<PartOverride>,
    effects: Vec<Effect>,
}
struct Layer {
    skins: Mutex<EntitySkins>,
    queue: Mutex<Vec<Cue>>,
}
impl EntityRenderLayer for Layer {
    fn submit(
        &self,
        e: &EntityRenderState,
        _: Option<&PosedParts>,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let mut cache = self.skins.lock().unwrap();
        let Some(uuid) = cache.render_uuid(e) else {
            return Ok(());
        };
        let Some((skin, pose)) = cache.animated_frame(e, &Inputs::from_entity(e)) else {
            return Ok(());
        };
        let effects = cache.take_effects(uuid);
        drop(cache);
        let yaw = e.living.map_or(e.yaw, |l| l.body_rot);
        draw.translate([0., 1., 0.]);
        draw.rotate_about([0., 1., 0.], -yaw, [0.; 3]);
        skin.draw(draw, &pose, 0xffffffff);
        if !effects.is_empty() {
            let mut q = self.queue.lock().unwrap();
            if q.len() < 32 {
                q.push(Cue {
                    uuid,
                    id: e.id,
                    yaw,
                    pose,
                    effects,
                })
            }
        }
        Ok(())
    }
}
pub struct Lab {
    layer: Arc<Layer>,
    screen: Mutex<Option<Picker>>,
    ready: Mutex<Option<bool>>,
}
impl Default for Lab {
    fn default() -> Self {
        Self {
            layer: Arc::new(Layer {
                skins: Mutex::new(EntitySkins::new(&key())),
                queue: Mutex::new(vec![]),
            }),
            screen: Mutex::new(None),
            ready: Mutex::new(None),
        }
    }
}
#[mod_api::horizon_mod]
impl Hooks for Lab {
    fn register(&self, r: &mut dyn mod_api::Registrar, _: &RegistrationContext) {
        let mut skins = self.layer.skins.lock().unwrap();
        for name in [
            "cloud",
            "flame",
            "smoke",
            "heart",
            "end_rod",
            "happy_villager",
        ] {
            let id = format!("minecraft:{name}");
            skins.bind_particle(&id, r.particle_key(&id));
        }
    }
    fn register_entity_render_state_modifiers(
        &self,
        _: &RegistrationContext,
        e: &mut mod_api::RegisterEntityRenderStateModifiersEvent<'_>,
    ) {
        e.modifiers
            .register(FOX.into(), Arc::new(SkinIdentity(key())));
    }
    fn register_entity_layers(
        &self,
        _: &RegistrationContext,
        e: &mut mod_api::RegisterEntityLayersEvent<'_>,
    ) {
        let _ = e
            .layers
            .add(LayerTarget::Entity(FOX.into()), self.layer.clone());
    }
    fn client_level_unload(
        &self,
        h: &mut dyn ClientHost,
        _: &mut mod_api::ClientLevelUnloadEvent<'_>,
    ) {
        if let Some(mut p) = self.screen.lock().unwrap().take() {
            p.dispose(h)
        }
        self.layer.skins.lock().unwrap().clear(h);
        self.layer.queue.lock().unwrap().clear();
        *self.ready.lock().unwrap() = None;
    }
    fn entity_interact(
        &self,
        side: HostSide<'_>,
        e: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Client(h) = side else {
            return None;
        };
        if e.kind != FOX
            || e.hand != Hand::Main
            || e.stack.is_some()
            || *self.ready.lock().unwrap() != Some(true)
        {
            return None;
        }
        let Some(uuid) = h.entity(e.entity as u32)?.known_uuid(h) else {
            let _ = h.chat_line(Text::literal("YSM Lab · 等待实体 UUID 同步"));
            return None;
        };
        let open = Picker::open(
            h,
            &self.layer.skins.lock().unwrap(),
            ID,
            "models",
            PROFILE,
            uuid,
        );
        match open {
            Ok(p) => {
                *self.screen.lock().unwrap() = Some(p);
                Some(InteractionResult::Consume)
            }
            Err(msg) => {
                let _ = h.chat_line(Text::literal(msg));
                None
            }
        }
    }
    fn screen_render_post(&self, h: &dyn ClientHost, e: &mut ScreenRenderPostEvent<'_>) {
        if let Some(p) = self.screen.lock().unwrap().as_mut() {
            p.render(h, e)
        }
    }
    fn screen_mouse_button_pressed_pre(
        &self,
        h: &dyn ClientHost,
        e: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        self.screen
            .lock()
            .unwrap()
            .as_mut()
            .map_or(Flow::Continue, |p| p.press(h, e))
    }
    fn client_tick_pre(&self, h: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        if h.playing() && self.ready.lock().unwrap().is_none() {
            let mut skins = self.layer.skins.lock().unwrap();
            if let Err(msg) = skins.restore_world(h.data_files(), PROFILE) {
                *self.ready.lock().unwrap() = Some(false);
                let _ = h.chat_line(Text::literal(format!("YSM Lab · {msg}")));
                return;
            }
            if let Ok(errors) = reload_selected(h, &mut skins, ID, "models", AUTO) {
                if let Some(first) = errors.first() {
                    let _ = h.chat_line(Text::literal(format!("YSM Lab · {first}")));
                }
            }
            *self.ready.lock().unwrap() = Some(true);
        }
        let events = std::mem::take(&mut *self.layer.queue.lock().unwrap());
        for cue in events {
            let Some(entity) = h.entity(cue.id) else {
                continue;
            };
            if entity.known_uuid(h) != Some(cue.uuid) {
                continue;
            }
            let Some(mut at) = entity.position_at(h, 1.) else {
                continue;
            };
            at[1] += 1.;
            if let Some(res) = self.layer.skins.lock().unwrap().resources(cue.uuid) {
                res.emit(h, cue.effects, &cue.pose, at, cue.yaw, 1., [0., 0.02, 0.]);
            }
        }
        let mut screen = self.screen.lock().unwrap();
        if let Some(p) = screen.as_mut() {
            if p.tick(h, &mut self.layer.skins.lock().unwrap(), PROFILE, AUTO) {
                *screen = None
            }
        }
    }
}
