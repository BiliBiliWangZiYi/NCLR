//! Civilization native mod for Horizon (Minecraft 26.4.1 in Rust).
mod forage;
mod hearth;
mod journal;
mod knapping;
mod lang;
mod outcrop;
mod paleo;
mod rubble;
mod stance;
mod tinder;
mod tools;
mod trees;
mod wildlife;
use wildlife::hunt::fishing::view as fishing_view;

use mod_api::{
    self, BlockDropsEvent, BlocksEvent, BreakBlockEvent, Flow, Hooks, HostSide, ItemsEvent,
    LevelHost, PlayerDestroyedBlockEvent, PlayerHarvestCheckEvent, PrepareItemCraftEvent,
    Registrar, RegistrationContext, RightClickBlockEvent, ServerHost,
};

fn declare_items(event: &mut ItemsEvent<'_>) {
    rubble::declare_items(event);
    tools::declare_items(event);
    forage::items(event);
    hearth::items(event);
    tinder::items(event);
    paleo::items(event);
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn standalone_models(
        &self,
        _: &RegistrationContext,
        e: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        trees::fall::models(e);
        hearth::cooking::models(e);
        e.models.push(hearth::bow::PULLING.into());
        fishing_view::models(e);
    }
    fn model_baking_completed(
        &self,
        h: &mut dyn mod_api::ClientHost,
        _: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        hearth::bow::resolve_model(h);
        fishing_view::resolve(h);
    }

    fn register_block_tint_sources(
        &self,
        _: &RegistrationContext,
        event: &mut mod_api::RegisterBlockTintSourcesEvent<'_>,
    ) {
        trees::growth::tints(event);
    }

    fn register_entity_renderers(
        &self,
        _: &RegistrationContext,
        e: &mut mod_api::RegisterEntityRenderersEvent,
    ) {
        wildlife::renderers(e);
    }
    fn finalize_spawn(&self, _: &dyn mod_api::Host, e: &mut mod_api::FinalizeSpawnEvent) -> Flow {
        wildlife::finalize(e);
        Flow::Continue
    }
    fn entity_join_level(
        &self,
        h: &mut dyn ServerHost,
        e: &mut mod_api::EntityJoinLevelEvent,
    ) -> Flow {
        wildlife::restore_health_cap(h, e);
        Flow::Continue
    }
    fn mob_spawn_placement_check(
        &self,
        h: &dyn mod_api::Host,
        e: &mut mod_api::MobSpawnPlacementCheckEvent,
    ) {
        wildlife::placement(h, e);
    }
    fn mob_spawn_position_check(
        &self,
        h: &dyn mod_api::Host,
        e: &mut mod_api::MobSpawnPositionCheckEvent,
    ) {
        wildlife::position(h, e);
    }
    fn entity_interact(
        &self,
        side: HostSide,
        e: &mut mod_api::EntityInteractEvent,
    ) -> Option<mod_api::InteractionResult> {
        wildlife::hunt::carcass::interact(side, e)
            .or_else(|| wildlife::animal(e.kind).map(|_| mod_api::InteractionResult::Fail))
    }
    fn menu_clicked(&self, h: &mut dyn ServerHost, e: &mut mod_api::MenuClickedEvent) {
        wildlife::hunt::carcass::clicked(h, e);
    }
    fn menu_closed(&self, _: &mut dyn ServerHost, e: &mut mod_api::MenuClosedEvent) {
        wildlife::hunt::carcass::close(e);
    }
    fn register_entity_layers(
        &self,
        _: &RegistrationContext,
        e: &mut mod_api::RegisterEntityLayersEvent,
    ) {
        trees::chop::layers(e.layers);
    }

    fn register_model_loaders(
        &self,
        _: &RegistrationContext,
        event: &mut mod_api::RegisterModelLoadersEvent<'_>,
    ) {
        event.loaders.push(tinder::cap::LOADER.into());
        event.loaders.push(hearth::frame::LOADER.into());
        event.loaders.push(hearth::firewood::LOADER.into());
    }

    fn bake_model_loader(
        &self,
        _: &RegistrationContext,
        event: &mut mod_api::BakeModelLoaderEvent<'_>,
    ) {
        if event.loader == tinder::cap::LOADER {
            tinder::cap::bake(event.quads);
        } else if event.loader == hearth::frame::LOADER {
            hearth::frame::bake(event.quads);
        } else if event.loader == hearth::firewood::LOADER {
            hearth::firewood::bake(event.model, event.quads);
        }
    }

    fn screen_render_post(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenRenderPostEvent<'_>,
    ) {
        knapping::window::draw(host, event.draw);
        journal::draw(host, event.screen, event.draw);
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if journal::click(host, event.screen, event.button, event.modifiers) {
            return Flow::Cancel;
        }
        knapping::window::click(host, event.button)
    }

    fn living_model_posed(
        &self,
        _: &dyn mod_api::LoopContext,
        e: &mut mod_api::LivingModelPosedEvent,
    ) {
        trees::chop::pose(e);
        hearth::strike::pose(e);
    }

    fn render_first_person_body(
        &self,
        _: &dyn mod_api::ClientHost,
        e: &mut mod_api::RenderFirstPersonBodyEvent,
    ) {
        trees::chop::body(e);
        hearth::strike::body(e);
    }

    fn client_disconnecting(
        &self,
        _: &dyn mod_api::ClientHost,
        _: &mut mod_api::ClientDisconnectingEvent,
    ) {
        journal::reset();
        paleo::climate::clear();
        hearth::strike::clear();
    }

    fn render_hand(
        &self,
        _: &dyn mod_api::ClientHost,
        event: &mut mod_api::RenderHandEvent,
    ) -> Flow {
        if trees::chop::active(event.render.player_entity_id as u32)
            || fishing_view::replaces(event.render.hand)
        {
            return Flow::Cancel;
        }
        hearth::strike::render(event)
    }

    fn play_sound(&self, _: &dyn mod_api::LoopContext, e: &mut mod_api::PlaySoundEvent) {
        trees::chop::sound(e);
    }

    fn render_frame_pre(
        &self,
        host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::RenderFramePreEvent,
    ) {
        trees::chop::frame(host, event.world_partial_tick);
        hearth::strike::frame(host);
        knapping::window::flush(host);
        hearth::remainder::frame(host);
        journal::frame(host);
    }

    fn render_level_stage(
        &self,
        h: &dyn mod_api::ClientHost,
        e: &mut mod_api::RenderLevelStageEvent<'_>,
    ) {
        trees::fall::render(e);
        fishing_view::render(h, e);
    }
    fn client_level_unload(
        &self,
        _: &mut dyn mod_api::ClientHost,
        _: &mut mod_api::ClientLevelUnloadEvent<'_>,
    ) {
        trees::chop::reset();
        trees::fall::clear();
        fishing_view::clear();
        paleo::climate::clear();
    }
    fn server_stopping(&self, h: &mut dyn ServerHost, _: &mut mod_api::ServerStoppingEvent) {
        trees::flush(h);
    }
    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut mod_api::ServerStoppedEvent) {
        trees::reset();
        hearth::bundling::reset();
        hearth::strike::reset();
        hearth::bow::reset();
        knapping::reset_sessions();
        wildlife::hunt::carcass::reset();
    }

    fn blocks(&self, _context: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        paleo::blocks(event);
        paleo::lighting::blocks(event);
        forage::blocks(event);
        hearth::blocks(event);
        tinder::blocks(event);
        trees::growth::blocks(event);
        rubble::declare_blocks(event);
        knapping::declare_blocks(event);
    }

    fn items(&self, _context: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        declare_items(event);
    }

    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        trees::chop::register(r);
        trees::growth::register(r);
        trees::fall::register(r);
        rubble::register(r);
        outcrop::register(r);
        knapping::register(r);
        tools::register(r);
        forage::register(r);
        hearth::register(r);
        tinder::register(r);
        journal::register(r);
        wildlife::register(r);
        paleo::register(r);
    }

    fn right_click_block(
        &self,
        mut host: HostSide<'_>,
        event: &mut RightClickBlockEvent<'_>,
    ) -> Flow {
        forage::prevent_planting(event);
        if let Some(flow) = paleo::basket_click(host.reborrow(), event) {
            return flow;
        }
        if let HostSide::Server(server) = host.reborrow()
            && (paleo::lighting::click(server, event).is_some()
                || paleo::click(server, event).is_some()
                || forage::click(server, event).is_some()
                || tinder::click(server, event).is_some()
                || hearth::bow::click(server, event).is_some()
                || hearth::click(server, event).is_some())
        {
            *event.use_block = mod_api::TriState::False;
            *event.use_item = mod_api::TriState::False;
            *event.cancellation_result = mod_api::InteractionResult::Success;
            return Flow::Cancel;
        }
        knapping::on_right_click_block(&mut host, event)
    }

    fn left_click_block(
        &self,
        h: &mut dyn ServerHost,
        e: &mut mod_api::LeftClickBlockEvent,
    ) -> Flow {
        if trees::chop::allow(h, e.pos, true) == Some(false) {
            return Flow::Cancel;
        }
        Flow::Continue
    }
    fn player_break_speed(&self, host: HostSide, e: &mut mod_api::PlayerBreakSpeedEvent) -> Flow {
        let _ = trees::chop::speed(host, e);
        Flow::Continue
    }
    fn client_break_progress(
        &self,
        h: &mut dyn mod_api::ClientHost,
        e: &mut mod_api::ClientBreakProgressEvent,
    ) {
        trees::chop::progress(h, e);
    }
    fn block_grow_feature(
        &self,
        l: &mut dyn mod_api::LevelRandomHost,
        e: &mut mod_api::BlockGrowFeatureEvent<'_>,
    ) -> Flow {
        trees::growth::intercept(l, e);
        Flow::Continue
    }
    fn block_changed_by(&self, l: &dyn LevelHost, e: &mut mod_api::BlockChangedByEvent) {
        trees::placed::changed(l, e);
    }
    fn level_tick_post(&self, host: HostSide, e: &mut mod_api::LevelTickPostEvent) {
        if let HostSide::Server(h) = host {
            trees::placed::commit(h, e.level);
            trees::growth::tick(h, e.level);
        }
    }
    fn block_tool_modification(
        &self,
        _: &dyn mod_api::Host,
        e: &mut mod_api::BlockToolModificationEvent<'_>,
    ) -> Flow {
        if e.tool.ability == mod_api::ToolAbility::AxeStrip {
            *e.final_state = None;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn player_destroyed_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerDestroyedBlockEvent,
    ) {
        let _ = trees::fell(host, event);
        knapping::on_player_destroyed_block(host, event);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::ServerTickEvent<'_>) {
        if let mod_api::ServerTickPhase::ServerTickEnd { world_running, .. } = event.phase {
            if world_running {
                trees::tick(host);
            }
            hearth::bundling::flush(host);
            hearth::strike::tick(host);
            hearth::bow::tick(host);
        }
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if journal::key(host, event.screen, event.key, event.repeat, event.modifiers) {
            return Flow::Cancel;
        }
        if !event.cancelled && !event.repeat && hearth::remainder::close_key(host, event.key) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_mouse_scrolled_pre(
        &self,
        _: &dyn mod_api::ClientHost,
        e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if journal::scroll(e.screen, e.scroll[1]) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
    fn screen_preedit_pre(
        &self,
        _: &dyn mod_api::ClientHost,
        e: &mut mod_api::ScreenPreeditPreEvent<'_>,
    ) -> Flow {
        if journal::preedit(e.screen, e.full_text, e.caret_position) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
    fn screen_char_typed_pre(
        &self,
        host: &dyn mod_api::ClientHost,
        e: &mut mod_api::ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if journal::typed(host, e.c) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
    fn screen_mouse_button_released_pre(
        &self,
        _: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if journal::release(event.button, event.screen.mouse) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
    fn render_tooltip_pre(
        &self,
        _: &dyn mod_api::ClientHost,
        _: &mut mod_api::RenderTooltipPreEvent<'_>,
    ) -> Flow {
        if journal::open() {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
    fn screen_mouse_dragged_pre(
        &self,
        _: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        if journal::drag(event.button, event.screen.mouse, event.delta) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
    fn screen_closing(&self, _: &dyn mod_api::ClientHost, _: &mut mod_api::ScreenClosingEvent<'_>) {
        journal::close();
        hearth::remainder::reset();
    }

    fn register_range_select_item_model_property(
        &self,
        _: &RegistrationContext,
        event: &mut mod_api::RegisterRangeSelectItemModelPropertyEvent<'_>,
    ) {
        event.properties.push(hearth::bundling::GROUPS.into());
    }

    fn item_model_range_property(
        &self,
        _: &dyn mod_api::ClientHost,
        event: &mut mod_api::ItemModelRangePropertyEvent<'_>,
    ) {
        if event.property == hearth::bundling::GROUPS {
            event.value = f32::from(hearth::bundling::groups(event.stack));
        }
    }

    fn item_tooltip(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ItemTooltipEvent<'_>,
    ) {
        let id = event.stack.item().id(host);
        // Keep live stack state (wear, bundle size, expiry). Static recipe
        // spoilers belong to the opt-in developer catalogue only.
        if journal::debug_enabled() {
            let hint = match id.as_str() {
                id if rubble::HAMMERSTONES.contains(&id) => Some("hammerstone"),
                "civilization:hazelnut" | "civilization:hazelnut_kernel" => Some("shell"),
                tinder::FLESH | tinder::AMADOU => Some("pound"),
                "civilization:firewood" | "civilization:firewood_bundle" => Some("pack"),
                forage::STICK | forage::HARD => Some("harden"),
                _ => None,
            };
            if let Some(key) = hint {
                event.lines.push((
                    mod_api::Text::translate(format!("tooltip.civilization.{key}"), vec![]),
                    0xffaaaaaa,
                ));
            }
            knapping::recipe_hint(event);
            hearth::cooking::recipe_hint(&id, event);
        }
        hearth::bundling::tooltip(event);
        hearth::ember::tooltip(host, event);
        paleo::tooltip(host, event);
        if journal::tooltip_known(&id) {
            event.lines.push((
                mod_api::Text::translate("journal.civilization.hint", vec![]),
                0xff8ccbb5,
            ));
        }
    }

    fn container_click(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::ContainerClickEvent<'_>,
    ) -> Flow {
        hearth::bundling::take(host, event)
    }

    fn prepare_item_craft(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PrepareItemCraftEvent<'_>,
    ) -> Option<mod_api::ItemStack> {
        tools::on_prepare_item_craft(host, event)
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        if forage::spent_root(host, event)
            || trees::chop::allow(host, event.pos, false) == Some(false)
        {
            return Flow::Cancel;
        }
        tools::on_break_block(host, event)
    }

    fn player_harvest_check(&self, host: HostSide<'_>, event: &mut PlayerHarvestCheckEvent) {
        tools::on_player_harvest_check(host, event);
    }

    fn data_pack_files(&self, _: &mut dyn ServerHost, event: &mut mod_api::DataPackFilesEvent<'_>) {
        forage::station_recipes(event);
    }

    fn item_crafted(&self, h: &mut dyn ServerHost, e: &mut mod_api::ItemCraftedEvent<'_>) {
        let id = e.stack.item().id(h);
        if e.recipe == "civilization:whittle_stick" && id == "minecraft:stick" {
            if let Some(p) = h.player(e.player) {
                journal::master(h, p, &id);
            }
        } else if id.starts_with("civilization:")
            && let Some(p) = h.player(e.player)
        {
            if id == "civilization:firewood" {
                journal::practice(h, p, "unpack");
            } else {
                journal::result(h, p, &id, Some("craft"));
                if id == paleo::lighting::TORCH && paleo::lighting::treated(e.stack) {
                    journal::practice(h, p, "coat");
                }
                if paleo::haft::bonded(e.stack) {
                    journal::practice(h, p, &format!("bond/{id}"));
                }
            }
        }
    }

    fn player_logged_in(&self, h: &mut dyn ServerHost, e: &mut mod_api::PlayerLoggedInEvent<'_>) {
        if let Some(p) = h.player(e.player) {
            journal::login(h, p);
        }
    }

    fn player_inventory_changed(
        &self,
        h: &mut dyn ServerHost,
        e: &mut mod_api::PlayerInventoryChangedEvent<'_>,
    ) {
        if let Some(p) = h.player(e.player) {
            journal::observe(h, p, e.stacks);
        }
    }

    fn modify_default_components(
        &self,
        _: &dyn mod_api::DataLoadContext,
        event: &mut mod_api::ModifyDefaultComponentsEvent<'_>,
    ) {
        forage::defaults(event);
        if let Some(size) = hearth::stack_limit(event.item) {
            event
                .components
                .insert("minecraft:max_stack_size".into(), size.into());
        }
    }

    fn player_tick_post(&self, side: HostSide, e: &mut mod_api::PlayerTickPostEvent) {
        if let HostSide::Server(h) = side {
            paleo::tick_player(h, e.player);
        }
    }
    fn hud_status_layout(
        &self,
        _: &mut dyn mod_api::ClientHost,
        e: &mut mod_api::HudStatusLayoutEvent<'_>,
    ) {
        paleo::climate::status_layout(e.layout);
    }
    fn gui_layer_post(&self, h: &dyn mod_api::ClientHost, e: &mut mod_api::GuiLayerPostEvent<'_>) {
        paleo::climate::hud(h, e);
    }
    fn can_continue_sleeping(
        &self,
        h: &mut dyn ServerHost,
        e: &mut mod_api::CanContinueSleepingEvent,
    ) -> Option<bool> {
        paleo::sleep(h, e)
    }
    fn player_deep_sleep(&self, h: &mut dyn ServerHost, e: &mut mod_api::PlayerDeepSleepEvent) {
        paleo::deep_sleep(h, e.player);
    }
    fn attack_entity(&self, h: &mut dyn ServerHost, e: &mut mod_api::AttackEntityEvent) -> Flow {
        wildlife::hunt::attack(h, e)
    }
    fn living_death_post(&self, h: &mut dyn ServerHost, e: &mut mod_api::LivingDeathPostEvent) {
        wildlife::death(h, e.entity);
    }
    fn living_drops(&self, h: &mut dyn ServerHost, e: &mut mod_api::LivingDropsEvent) -> Flow {
        wildlife::hunt::drops(h, e);
        Flow::Continue
    }
    fn living_entity_use_item_finish(
        &self,
        h: HostSide,
        e: &mut mod_api::LivingEntityUseItemFinishEvent,
    ) {
        if let HostSide::Server(h) = h {
            let _ = forage::eaten(h, e);
        }
    }
    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        // The player already received the packed basket. Keep normal loot
        // for destruction by the world, where no player packing ran.
        if event.breaker.is_some() && level.state_block(event.state) == Some(paleo::BASKET) {
            return Flow::Cancel;
        }
        tools::on_block_drops(level, event);
        forage::drops(level, event);
        trees::hold_drops(level, event);
        Flow::Continue
    }
}
