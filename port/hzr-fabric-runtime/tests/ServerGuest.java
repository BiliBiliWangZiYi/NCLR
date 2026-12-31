import net.fabricmc.fabric.api.command.v2.CommandRegistrationCallback;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerBlockEntityEvents;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerLifecycleEvents;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerTickEvents;
import net.fabricmc.fabric.api.event.player.AttackBlockCallback;
import net.fabricmc.fabric.api.event.player.PlayerBlockBreakEvents;
import net.fabricmc.fabric.api.event.player.UseBlockCallback;
import net.fabricmc.fabric.api.event.player.UseEntityCallback;
import net.fabricmc.fabric.api.event.player.UseItemCallback;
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

    public static void mixinTick() {
        mixinTicks++;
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
            + ";mixinTicks=" + mixinTicks;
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
