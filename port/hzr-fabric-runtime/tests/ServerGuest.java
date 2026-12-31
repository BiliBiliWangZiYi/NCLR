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
import net.minecraft.world.phys.BlockHitResult;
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

    public static void mixinTick() {
        mixinTicks++;
    }

    public static Object legacyWorldHandler() {
        return (java.util.function.BiConsumer<Object, Object>) (server, level) -> legacyWorldLoad++;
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
            + ";legacyWorld=" + legacyWorldLoad;
    }

    @Override
    public void onInitialize() {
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
            commandsDone = true;
        });
    }

    @Override
    public void onInitializeServer() {
        serverInitialized++;
    }
}
