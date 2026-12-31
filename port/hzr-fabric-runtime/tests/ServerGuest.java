import net.fabricmc.fabric.api.command.v2.CommandRegistrationCallback;
import net.fabricmc.fabric.api.entity.event.v1.ServerLivingEntityEvents;
import net.fabricmc.fabric.api.entity.event.v1.ServerPlayerEvents;
import net.fabricmc.fabric.api.event.lifecycle.v1.CommonLifecycleEvents;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerBlockEntityEvents;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerChunkEvents;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerEntityEvents;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerLevelEvents;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerLifecycleEvents;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerTickEvents;
import net.fabricmc.fabric.api.event.player.AttackBlockCallback;
import net.fabricmc.fabric.api.event.player.AttackEntityCallback;
import net.fabricmc.fabric.api.event.player.PlayerBlockBreakEvents;
import net.fabricmc.fabric.api.event.player.UseBlockCallback;
import net.fabricmc.fabric.api.event.player.UseEntityCallback;
import net.fabricmc.fabric.api.event.player.UseItemCallback;
import net.fabricmc.fabric.api.loot.v3.LootTableEvents;
import net.fabricmc.fabric.api.resource.ResourceManagerHelper;
import net.fabricmc.fabric.api.resource.SimpleSynchronousResourceReloadListener;
import net.fabricmc.fabric.api.resource.v1.ResourceLoader;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.resources.ResourceManager;
import net.fabricmc.fabric.api.networking.v1.PacketSender;
import net.fabricmc.fabric.api.networking.v1.PayloadTypeRegistry;
import net.fabricmc.fabric.api.networking.v1.ServerPlayConnectionEvents;
import net.fabricmc.fabric.api.networking.v1.ServerPlayNetworking;
import net.fabricmc.fabric.api.networking.v1.ServerConfigurationNetworking;
import net.fabricmc.fabric.api.networking.v1.ServerConfigurationConnectionEvents;
import net.fabricmc.fabric.api.networking.v1.ServerLoginNetworking;
import net.fabricmc.fabric.api.networking.v1.ServerLoginConnectionEvents;
import net.minecraft.network.FriendlyByteBuf;
import io.netty.buffer.Unpooled;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.commands.Commands;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.chat.Component;
import net.minecraft.network.codec.ByteBufCodecs;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload;
import net.minecraft.resources.Identifier;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.server.network.ServerGamePacketListenerImpl;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.gamerules.GameRules;
import net.minecraft.world.level.GameType;
import net.minecraft.sounds.SoundEvents;
import net.minecraft.sounds.SoundSource;
import net.minecraft.core.particles.ParticleTypes;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.EntitySpawnReason;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import java.util.List;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockBehaviour;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.context.UseOnContext;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.MobCategory;
import net.minecraft.world.damagesource.DamageSource;
import net.minecraft.world.phys.Vec3;
import net.minecraft.core.Registry;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.world.level.storage.ValueInput;
import net.minecraft.world.level.storage.ValueOutput;
import net.minecraft.world.phys.EntityHitResult;
import com.mojang.brigadier.arguments.IntegerArgumentType;
import com.mojang.brigadier.arguments.StringArgumentType;

public final class ServerGuest implements net.fabricmc.api.ModInitializer, net.fabricmc.api.DedicatedServerModInitializer {
    public record Ping(String text) implements CustomPacketPayload {
        public static final CustomPacketPayload.Type<Ping> TYPE =
            new CustomPacketPayload.Type<>(Identifier.fromNamespaceAndPath("serverguest", "ping"));
        public static final StreamCodec<RegistryFriendlyByteBuf, Ping> CODEC =
            StreamCodec.composite(ByteBufCodecs.STRING_UTF8, Ping::text, Ping::new);
        @Override
        public CustomPacketPayload.Type<? extends CustomPacketPayload> type() {
            return TYPE;
        }
    }

    public record Pong(String text) implements CustomPacketPayload {
        public static final CustomPacketPayload.Type<Pong> TYPE =
            new CustomPacketPayload.Type<>(Identifier.fromNamespaceAndPath("serverguest", "pong"));
        public static final StreamCodec<RegistryFriendlyByteBuf, Pong> CODEC =
            StreamCodec.composite(ByteBufCodecs.STRING_UTF8, Pong::text, Pong::new);
        @Override
        public CustomPacketPayload.Type<? extends CustomPacketPayload> type() {
            return TYPE;
        }
    }

    public record ConfigPing(String text) implements CustomPacketPayload {
        public static final CustomPacketPayload.Type<ConfigPing> TYPE =
            new CustomPacketPayload.Type<>(Identifier.fromNamespaceAndPath("serverguest", "config_ping"));
        public static final StreamCodec<FriendlyByteBuf, ConfigPing> CODEC =
            StreamCodec.composite(ByteBufCodecs.STRING_UTF8, ConfigPing::text, ConfigPing::new);
        @Override
        public CustomPacketPayload.Type<? extends CustomPacketPayload> type() {
            return TYPE;
        }
    }

    public record ConfigPong(String text) implements CustomPacketPayload {
        public static final CustomPacketPayload.Type<ConfigPong> TYPE =
            new CustomPacketPayload.Type<>(Identifier.fromNamespaceAndPath("serverguest", "config_pong"));
        public static final StreamCodec<FriendlyByteBuf, ConfigPong> CODEC =
            StreamCodec.composite(ByteBufCodecs.STRING_UTF8, ConfigPong::text, ConfigPong::new);
        @Override
        public CustomPacketPayload.Type<? extends CustomPacketPayload> type() {
            return TYPE;
        }
    }

    static int starting;
    static int started;
    static int stopping;
    static int stopped;
    static int serverTicks;
    static int endTicks;
    static int levelTicks;
    static int endLevelTicks;
    static int joins;
    static int leaves;
    static String joinedName = "";
    static int useBlock;
    static int attackBlock;
    static int useItem;
    static int useEntity;
    static int breakBefore;
    static int breakAfter;
    static int breakCanceled;
    static int blockEntityLoad;
    static int blockEntityUnload;
    static int payloads;
    static String payloadText = "";
    static int serverInitialized;
    static boolean commandsDone;
    static int commandRuns;
    static int mixinTicks;
    static int entityAllowLoad;
    static int entityLoad;
    static int entityUnload;
    static int equipmentChange;
    static int allowDamage;
    static int afterDamage;
    static int allowDeath;
    static int afterDeath;
    static int playerAllowDeath;
    static int copyFrom;
    static int afterRespawn;
    static int playerJoinEvents;
    static int playerLeaveEvents;
    static int chunkLoad;
    static int chunkGenerate;
    static int chunkUnload;
    static int chunkStatus;
    static int levelLoad;
    static int levelUnload;
    static int attackEntity;
    static int startReload;
    static int endReload;
    static int syncContents;
    static int tagsLoaded;
    static int lootLoaded;
    static int lootReplace;
    static int lootModify;
    static int reloadListener;
    static int resourceLoaderListener;
    static int legacyWorldLoad;
    static int reloadFunctionListener;
    static String probeReport = "";
    static long probeTime;
    static int canceledMessages;
    static int overrideChecks;
    static String suggestionReport = "";
    static int configBefore;
    static int configConfigure;
    static int configDisconnect;
    static int configPayloads;
    static String configText = "";
    static int configCanSend;
    static int loginInit;
    static int loginQuery;
    static int loginDisconnect;
    static int loginResponses;
    static String loginResponseText = "";
    static int blockUseItemOn;
    static int blockUseWithout;
    static int blockAttack;
    static int blockDestroy;
    static int blockPlace;
    static int blockPlacedBy;
    static int blockRemove;
    static int blockTick;
    static int blockRandomTick;
    static int itemUse;
    static int itemUseOn;
    static int itemInteract;
    static int entityTick;
    static int entityHurt;
    static int entityInteract;
    static String customError = "";

    public static final class GuestBlock extends Block {
        public GuestBlock(BlockBehaviour.Properties properties) {
            super(properties);
        }

        @Override
        protected InteractionResult useItemOn(ItemStack stack, BlockState state, Level level, BlockPos pos, Player player, InteractionHand hand, BlockHitResult hit) {
            blockUseItemOn++;
            return InteractionResult.SUCCESS;
        }

        @Override
        protected InteractionResult useWithoutItem(BlockState state, Level level, BlockPos pos, Player player, BlockHitResult hit) {
            blockUseWithout++;
            return InteractionResult.SUCCESS;
        }

        @Override
        protected void attack(BlockState state, Level level, BlockPos pos, Player player) {
            blockAttack++;
        }

        @Override
        public BlockState playerWillDestroy(Level level, BlockPos pos, BlockState state, Player player) {
            blockDestroy++;
            return state;
        }

        @Override
        protected void onPlace(BlockState state, Level level, BlockPos pos, BlockState oldState, boolean moved) {
            blockPlace++;
        }

        @Override
        public void setPlacedBy(Level level, BlockPos pos, BlockState state, LivingEntity entity, ItemStack stack) {
            blockPlacedBy++;
        }

        @Override
        protected void affectNeighborsAfterRemoval(BlockState state, ServerLevel level, BlockPos pos, boolean moved) {
            blockRemove++;
        }

        @Override
        protected void tick(BlockState state, ServerLevel level, BlockPos pos, net.minecraft.util.RandomSource random) {
            blockTick++;
        }

        @Override
        protected void randomTick(BlockState state, ServerLevel level, BlockPos pos, net.minecraft.util.RandomSource random) {
            blockRandomTick++;
        }
    }

    public static final class GuestNoItemBlock extends Block {
        public GuestNoItemBlock(BlockBehaviour.Properties properties) {
            super(properties);
        }

        @Override
        protected InteractionResult useWithoutItem(BlockState state, Level level, BlockPos pos, Player player, BlockHitResult hit) {
            blockUseWithout++;
            return InteractionResult.SUCCESS;
        }
    }

    public static final class GuestItem extends Item {
        public GuestItem(Item.Properties properties) {
            super(properties);
        }

        @Override
        public InteractionResult use(Level level, Player player, InteractionHand hand) {
            itemUse++;
            return InteractionResult.SUCCESS;
        }

        @Override
        public InteractionResult useOn(UseOnContext context) {
            itemUseOn++;
            return InteractionResult.SUCCESS;
        }

        @Override
        public InteractionResult interactLivingEntity(ItemStack stack, Player player, LivingEntity target, InteractionHand hand) {
            itemInteract++;
            return InteractionResult.SUCCESS;
        }
    }

    public static final class GuestEntity extends Entity {
        public GuestEntity(EntityType<?> type, Level level) {
            super(type, level);
        }

        @Override
        protected void defineSynchedData(SynchedEntityData.Builder builder) {
        }

        @Override
        protected void readAdditionalSaveData(ValueInput input) {
        }

        @Override
        protected void addAdditionalSaveData(ValueOutput output) {
        }

        @Override
        public void tick() {
            super.tick();
            entityTick++;
        }

        @Override
        public boolean hurtServer(ServerLevel level, DamageSource source, float amount) {
            entityHurt++;
            return amount < 50.0f;
        }

        @Override
        public InteractionResult interact(Player player, InteractionHand hand, Vec3 location) {
            entityInteract++;
            return InteractionResult.SUCCESS;
        }
    }

    public static void mixinTick() {
        mixinTicks++;
    }

    public static Object legacyWorldHandler() {
        return (java.util.function.BiConsumer<Object, Object>) (server, level) -> legacyWorldLoad++;
    }

    public static void cancelCi(CallbackInfo ci) {
        canceledMessages++;
        ci.cancel();
    }

    public static void overrideEffect(CallbackInfoReturnable<Boolean> cir) {
        overrideChecks++;
        cir.setReturnValue(false);
    }

    public static void probe(MinecraftServer server, ServerPlayer player, ServerLevel level) {
        BlockPos pos = new BlockPos(4, 65, 4);
        BlockState before = level.getBlockState(pos);
        boolean set = level.setBlock(pos, Blocks.STONE.defaultBlockState(), 3);
        BlockState after = level.getBlockState(pos);
        BlockEntity be = level.getBlockEntity(pos);
        String beId = "";
        if (be != null) {
            beId = be.saveWithFullMetadata((net.minecraft.core.HolderLookup.Provider) null).getString("id").orElse("");
            be.setChanged();
        }
        boolean rule = level.getGameRules().get(GameRules.KEEP_INVENTORY);
        level.getGameRules().set(GameRules.KEEP_INVENTORY, true, server);
        probeTime = level.getGameTime();
        level.playSound(null, 4.5, 65.0, 4.5, SoundEvents.NOTE_BLOCK_PLING, SoundSource.MASTER, 1.0f, 1.0f);
        int particles = level.sendParticles(ParticleTypes.SMOKE, 4.5, 65.0, 4.5, 3, 0.1, 0.1, 0.1, 0.0);
        player.sendSystemMessage(Component.literal("probe-msg"));
        boolean teleported = player.teleportTo(level, 8.0, 66.0, 8.0, java.util.Set.of(), 90.0f, 10.0f, true);
        player.setGameMode(GameType.SURVIVAL);
        boolean mode = player.setGameMode(GameType.CREATIVE);
        player.addEffect(new MobEffectInstance(MobEffects.SPEED, 100, 1));
        boolean has = player.hasEffect(MobEffects.SPEED);
        player.getInventory().setItem(0, new ItemStack(Items.DIAMOND, 2));
        List<Entity> nearby = level.getEntities((Entity) null, new AABB(0, 60, 0, 16, 80, 16), e -> true);
        Entity spawned = EntityTypes.PIG.spawn(level, pos, EntitySpawnReason.COMMAND);
        boolean added = level.addFreshEntity(EntityTypes.COW.create(level, EntitySpawnReason.COMMAND));
        probeReport = set + "," + before.getBlock().getName().getString() + "," + after.getBlock().getName().getString()
            + "," + rule + "," + particles + "," + teleported + "," + mode + "," + has + "," + nearby.size()
            + "," + (spawned != null) + "," + added + "," + probeTime + "," + canceledMessages + "," + overrideChecks + "," + beId;
    }

    public static String report() {
        return "lifecycle=" + starting + "," + started + "," + stopping + "," + stopped
            + ";serverInit=" + serverInitialized
            + ";ticks=" + serverTicks + "," + endTicks + "," + levelTicks + "," + endLevelTicks
            + ";players=" + joins + "," + leaves + "," + joinedName
            + ";hooks=" + useBlock + "," + attackBlock + "," + useItem + "," + useEntity
            + ";break=" + breakBefore + "," + breakAfter + "," + breakCanceled
            + ";be=" + blockEntityLoad + "," + blockEntityUnload
            + ";payload=" + payloads + "," + payloadText
            + ";commands=" + commandsDone
            + ";commandRuns=" + commandRuns
            + ";mixinTicks=" + mixinTicks
            + ";entity=" + entityAllowLoad + "," + entityLoad + "," + entityUnload + "," + equipmentChange
            + ";damage=" + allowDamage + "," + afterDamage + "," + allowDeath + "," + afterDeath
            + ";playerEvents=" + playerAllowDeath + "," + copyFrom + "," + afterRespawn + "," + playerJoinEvents + "," + playerLeaveEvents
            + ";chunks=" + chunkLoad + "," + chunkGenerate + "," + chunkUnload + "," + chunkStatus
            + ";levels=" + levelLoad + "," + levelUnload
            + ";attackEntity=" + attackEntity
            + ";reload=" + startReload + "," + endReload + "," + syncContents + "," + tagsLoaded + "," + lootLoaded + "," + lootReplace + "," + lootModify + "," + reloadListener + "," + resourceLoaderListener + "," + reloadFunctionListener
            + ";legacyWorld=" + legacyWorldLoad
            + ";probe=" + probeReport
            + ";config=" + configBefore + "," + configConfigure + "," + configDisconnect + "," + configPayloads + "," + configText + "," + configCanSend
            + ";login=" + loginInit + "," + loginQuery + "," + loginDisconnect + "," + loginResponses + "," + loginResponseText
            + ";custom=" + blockUseItemOn + "," + blockUseWithout + "," + blockAttack + "," + blockDestroy + "," + blockPlace + "," + blockPlacedBy + "," + blockRemove + "," + blockTick + "," + blockRandomTick
            + "," + itemUse + "," + itemUseOn + "," + itemInteract + "," + entityTick + "," + entityHurt + "," + entityInteract + "," + customError;
    }

    @Override
    public void onInitialize() {
        try {
            ResourceKey<EntityType<?>> guestKey = ResourceKey.create(Registries.ENTITY_TYPE, Identifier.fromNamespaceAndPath("serverguest", "guest_entity"));
            Registry.register(BuiltInRegistries.BLOCK, Identifier.fromNamespaceAndPath("serverguest", "guest_block"), new GuestBlock(BlockBehaviour.Properties.of().strength(1.0f)));
            Registry.register(BuiltInRegistries.BLOCK, Identifier.fromNamespaceAndPath("serverguest", "guest_no_item_block"), new GuestNoItemBlock(BlockBehaviour.Properties.of().strength(1.0f)));
            Registry.register(BuiltInRegistries.ITEM, Identifier.fromNamespaceAndPath("serverguest", "guest_item"), new GuestItem(new Item.Properties()));
            Registry.register(BuiltInRegistries.ENTITY_TYPE, guestKey, EntityType.Builder.of(GuestEntity::new, MobCategory.MISC).sized(0.6f, 1.8f).build(guestKey));
        } catch (Throwable error) {
            customError = error.toString();
        }
        ServerLifecycleEvents.SERVER_STARTING.register(server -> starting++);
        ServerLifecycleEvents.SERVER_STARTED.register(server -> started++);
        ServerLifecycleEvents.SERVER_STOPPING.register(server -> stopping++);
        ServerLifecycleEvents.SERVER_STOPPED.register(server -> stopped++);
        ServerTickEvents.START_SERVER_TICK.register(server -> serverTicks++);
        ServerTickEvents.END_SERVER_TICK.register(server -> endTicks++);
        ServerTickEvents.START_LEVEL_TICK.register(level -> {
            if (!level.isClientSide()) {
                levelTicks++;
            }
        });
        ServerTickEvents.END_LEVEL_TICK.register(level -> {
            if (!level.isClientSide()) {
                endLevelTicks++;
            }
        });
        ServerPlayConnectionEvents.JOIN.register((handler, sender, server) -> {
            joins++;
            ServerPlayer player = handler.player;
            joinedName = player.getName().getString();
            sender.sendPacket(new Pong("welcome:" + joinedName));
        });
        ServerPlayConnectionEvents.DISCONNECT.register((handler, server) -> leaves++);

        PayloadTypeRegistry.serverboundPlay().register(Ping.TYPE, Ping.CODEC);
        PayloadTypeRegistry.clientboundPlay().register(Pong.TYPE, Pong.CODEC);
        ServerPlayNetworking.registerGlobalReceiver(Ping.TYPE, (payload, context) -> {
            payloads++;
            payloadText = payload.text();
            context.responseSender().sendPacket(new Pong("echo:" + payloadText));
        });
        PayloadTypeRegistry.serverboundConfiguration().register(ConfigPing.TYPE, ConfigPing.CODEC);
        PayloadTypeRegistry.clientboundConfiguration().register(ConfigPong.TYPE, ConfigPong.CODEC);
        ServerConfigurationNetworking.registerGlobalReceiver(ConfigPing.TYPE, (payload, context) -> {
            configPayloads++;
            configText = payload.text();
            context.responseSender().sendPacket(new ConfigPong("config:" + configText));
        });
        ServerConfigurationConnectionEvents.BEFORE_CONFIGURE.register((handler, server) -> configBefore++);
        ServerConfigurationConnectionEvents.CONFIGURE.register((handler, server) -> {
            configConfigure++;
            configCanSend = ServerConfigurationNetworking.canSend(handler, ConfigPong.TYPE) ? 1 : 0;
        });
        ServerConfigurationConnectionEvents.DISCONNECT.register((handler, server) -> configDisconnect++);
        ServerLoginConnectionEvents.INIT.register((handler, server) -> loginInit++);
        ServerLoginConnectionEvents.QUERY_START.register((handler, server, sender, synchronizer) -> {
            loginQuery++;
            FriendlyByteBuf buf = new FriendlyByteBuf(Unpooled.buffer());
            buf.writeUtf("query");
            sender.sendPacket(Identifier.fromNamespaceAndPath("serverguest", "login_query"), buf);
        });
        ServerLoginConnectionEvents.DISCONNECT.register((handler, server) -> loginDisconnect++);
        ServerLoginNetworking.registerGlobalReceiver(
            Identifier.fromNamespaceAndPath("serverguest", "login_query"),
            (server, handler, understood, buf, synchronizer, sender) -> {
                loginResponses++;
                if (understood) {
                    loginResponseText = buf.readUtf();
                }
            });

        UseBlockCallback.EVENT.register((player, world, hand, hit) -> {
            useBlock++;
            if (hit.getBlockPos().getX() == 1337) {
                return InteractionResult.FAIL;
            }
            return InteractionResult.PASS;
        });
        AttackBlockCallback.EVENT.register((player, world, hand, pos, direction) -> {
            attackBlock++;
            if (pos.getY() == 1337) {
                return InteractionResult.FAIL;
            }
            return InteractionResult.PASS;
        });
        UseItemCallback.EVENT.register((player, world, hand) -> {
            useItem++;
            return InteractionResult.PASS;
        });
        UseEntityCallback.EVENT.register((player, world, hand, entity, hit) -> {
            useEntity++;
            return InteractionResult.PASS;
        });
        PlayerBlockBreakEvents.BEFORE.register((world, player, pos, state, entity) -> {
            breakBefore++;
            return pos.getY() != 1337;
        });
        PlayerBlockBreakEvents.AFTER.register((world, player, pos, state, entity) -> breakAfter++);
        PlayerBlockBreakEvents.CANCELED.register((world, player, pos, state, entity) -> breakCanceled++);
        ServerBlockEntityEvents.BLOCK_ENTITY_LOAD.register((entity, world) -> blockEntityLoad++);
        ServerBlockEntityEvents.BLOCK_ENTITY_UNLOAD.register((entity, world) -> blockEntityUnload++);

        ServerEntityEvents.ALLOW_LOAD.register((entity, world, reason, loaded) -> {
            entityAllowLoad++;
            return true;
        });
        ServerEntityEvents.ENTITY_LOAD.register((entity, world) -> entityLoad++);
        ServerEntityEvents.ENTITY_UNLOAD.register((entity, world) -> entityUnload++);
        ServerEntityEvents.EQUIPMENT_CHANGE.register((entity, slot, from, to) -> equipmentChange++);
        ServerLivingEntityEvents.ALLOW_DAMAGE.register((entity, source, amount) -> {
            allowDamage++;
            return true;
        });
        ServerLivingEntityEvents.AFTER_DAMAGE.register((entity, source, original, amount, blocked) -> afterDamage++);
        ServerLivingEntityEvents.ALLOW_DEATH.register((entity, source, amount) -> {
            allowDeath++;
            return true;
        });
        ServerLivingEntityEvents.AFTER_DEATH.register((entity, source) -> afterDeath++);
        ServerPlayerEvents.ALLOW_DEATH.register((player, source, amount) -> {
            playerAllowDeath++;
            return true;
        });
        ServerPlayerEvents.COPY_FROM.register((newPlayer, oldPlayer, alive) -> copyFrom++);
        ServerPlayerEvents.AFTER_RESPAWN.register((newPlayer, oldPlayer, alive) -> afterRespawn++);
        ServerPlayerEvents.JOIN.register(player -> playerJoinEvents++);
        ServerPlayerEvents.LEAVE.register(player -> playerLeaveEvents++);
        ServerChunkEvents.CHUNK_LOAD.register((world, chunk, newChunk) -> chunkLoad++);
        ServerChunkEvents.CHUNK_GENERATE.register((world, chunk) -> chunkGenerate++);
        ServerChunkEvents.CHUNK_UNLOAD.register((world, chunk) -> chunkUnload++);
        ServerChunkEvents.FULL_CHUNK_STATUS_CHANGE.register((world, chunk, oldStatus, newStatus) -> chunkStatus++);
        ServerLevelEvents.LOAD.register((server, world) -> levelLoad++);
        ServerLevelEvents.UNLOAD.register((server, world) -> levelUnload++);
        AttackEntityCallback.EVENT.register((player, world, hand, entity, hit) -> {
            attackEntity++;
            return InteractionResult.PASS;
        });
        ServerLifecycleEvents.START_DATA_PACK_RELOAD.register((server, manager) -> startReload++);
        ServerLifecycleEvents.END_DATA_PACK_RELOAD.register((server, manager, success) -> endReload++);
        ServerLifecycleEvents.SYNC_DATA_PACK_CONTENTS.register((player, joined) -> syncContents++);
        CommonLifecycleEvents.TAGS_LOADED.register((registries, client) -> tagsLoaded++);
        LootTableEvents.ALL_LOADED.register((manager, tables) -> lootLoaded++);
        LootTableEvents.REPLACE.register((key, table, source, registries) -> {
            lootReplace++;
            return table;
        });
        LootTableEvents.MODIFY.register((key, builder, source, registries) -> lootModify++);
        ResourceManagerHelper.get(PackType.SERVER_DATA).registerReloadListener(new SimpleSynchronousResourceReloadListener() {
            @Override
            public Identifier getFabricId() {
                return Identifier.fromNamespaceAndPath("serverguest", "reload");
            }

            @Override
            public void onResourceManagerReload(ResourceManager manager) {
                reloadListener++;
            }
        });
        ResourceLoader.get(PackType.SERVER_DATA).registerReloadListener(
            Identifier.fromNamespaceAndPath("serverguest", "reload_v1"),
            new SimpleSynchronousResourceReloadListener() {
                @Override
                public Identifier getFabricId() {
                    return Identifier.fromNamespaceAndPath("serverguest", "reload_v1");
                }

                @Override
                public void onResourceManagerReload(ResourceManager manager) {
                    resourceLoaderListener++;
                }
            });
        ResourceManagerHelper.get(PackType.SERVER_DATA).registerReloadListener(
            Identifier.fromNamespaceAndPath("serverguest", "reload_fn"),
            registries -> new SimpleSynchronousResourceReloadListener() {
                @Override
                public Identifier getFabricId() {
                    return Identifier.fromNamespaceAndPath("serverguest", "reload_fn");
                }

                @Override
                public void onResourceManagerReload(ResourceManager manager) {
                    reloadFunctionListener++;
                }
            });
        CommandRegistrationCallback.EVENT.register((dispatcher, registryAccess, environment) -> {
            dispatcher.register(Commands.literal("fabricping")
                .executes(context -> {
                    commandRuns++;
                    context.getSource().sendSuccess(() -> Component.literal("pong"), false);
                    return 1;
                })
                .then(Commands.argument("name", StringArgumentType.word())
                    .executes(context -> {
                        commandRuns++;
                        String name = context.getArgument("name", String.class);
                        context.getSource().sendSuccess(() -> Component.literal("pong:" + name), false);
                        return 1;
                    }))
                .then(Commands.argument("n", IntegerArgumentType.integer(1, 9))
                    .executes(context -> {
                        commandRuns++;
                        int n = context.getArgument("n", Integer.class);
                        context.getSource().sendSuccess(() -> Component.literal("n=" + n), false);
                        return 1;
                    })));
            dispatcher.register(Commands.literal("fabricprobe")
                .executes(context -> {
                    try {
                        probe(context.getSource().getServer(), context.getSource().getPlayerOrException(), context.getSource().getLevel());
                    } catch (Exception error) {
                        probeReport = "error:" + error;
                    }
                    return 1;
                }));
            dispatcher.register(Commands.literal("fabricpick")
                .requires(source -> source.getPlayer() != null)
                .then(Commands.argument("mode", StringArgumentType.word())
                    .suggests((context, builder) -> {
                        builder.suggest("alpha");
                        builder.suggest("beta");
                        return builder.buildFuture();
                    })
                    .executes(context -> {
                        suggestionReport = "picked:" + StringArgumentType.getString(context, "mode");
                        return 2;
                    })));
            commandsDone = true;
        });
    }

    @Override
    public void onInitializeServer() {
        serverInitialized++;
    }
}
