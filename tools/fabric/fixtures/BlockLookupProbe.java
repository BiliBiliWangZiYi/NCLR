// Test-only Fabric 26.3 fixture. The server places a custom block entity and
// asks the client to resolve it through BlockApiLookup. The client entrypoint
// is in BlockLookupClient.java so the server never loads client-only classes.
package lab;

import io.netty.buffer.ByteBuf;
import net.fabricmc.api.ModInitializer;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerTickEvents;
import net.fabricmc.fabric.api.lookup.v1.block.BlockApiLookup;
import net.fabricmc.fabric.api.networking.v1.PayloadTypeRegistry;
import net.fabricmc.fabric.api.networking.v1.ServerPlayConnectionEvents;
import net.fabricmc.fabric.api.networking.v1.ServerPlayNetworking;
import net.fabricmc.fabric.api.object.builder.v1.block.entity.FabricBlockEntityTypeBuilder;
import net.minecraft.core.BlockPos;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.Registry;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.chat.Component;
import net.minecraft.network.codec.ByteBufCodecs;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.network.protocol.game.ClientboundBlockEntityDataPacket;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.EntityBlock;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.entity.BlockEntityType;
import net.minecraft.world.level.block.state.BlockBehaviour;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.storage.ValueOutput;

public final class BlockLookupProbe implements ModInitializer {
    static final Identifier ID = id("probe");
    static final Block BLOCK = new ProbeBlock(
        BlockBehaviour.Properties.of().setId(ResourceKey.create(Registries.BLOCK, ID)));
    static BlockEntityType<ProbeBlockEntity> TYPE;

    public static final BlockApiLookup<String, String> LOOKUP_BE =
        BlockApiLookup.get(id("be"), String.class, String.class);
    public static final BlockApiLookup<String, String> LOOKUP_BLOCK =
        BlockApiLookup.get(id("block"), String.class, String.class);
    public static final BlockApiLookup<Object, String> LOOKUP_SELF =
        BlockApiLookup.get(id("self"), Object.class, String.class);
    public static final BlockApiLookup<String, String> LOOKUP_FALLBACK =
        BlockApiLookup.get(id("fallback"), String.class, String.class);

    static ServerPlayer pending;
    static int ticks;
    static int stage;

    static Identifier id(String key) {
        return Identifier.fromNamespaceAndPath("blocklookup", key);
    }

    @Override public void onInitialize() {
        Registry.register(BuiltInRegistries.BLOCK, ResourceKey.create(Registries.BLOCK, ID), BLOCK);
        TYPE = Registry.register(BuiltInRegistries.BLOCK_ENTITY_TYPE, ID,
            FabricBlockEntityTypeBuilder.create(ProbeBlockEntity::new, BLOCK).build());
        PayloadTypeRegistry.clientboundPlay().register(ProbeRequest.TYPE, ProbeRequest.CODEC);
        PayloadTypeRegistry.serverboundPlay().register(ProbeReply.TYPE, ProbeReply.CODEC);
        LOOKUP_BE.registerForBlockEntities(
            (be, ctx) -> "be:" + be.getBlockPos().getX() + ":" + ctx, TYPE);
        LOOKUP_BLOCK.registerForBlocks(
            (level, pos, state, be, ctx) -> "block:" + (state.getBlock() == BLOCK) + ":" + ctx,
            BLOCK);
        LOOKUP_SELF.registerSelf(TYPE);
        LOOKUP_FALLBACK.registerFallback(
            (level, pos, state, be, ctx) -> "fallback:" + ctx);
        ServerPlayNetworking.registerGlobalReceiver(ProbeReply.TYPE, (reply, context) -> {
            String result = "BLOCKLOOKUP " + reply.result();
            System.out.println(result);
            context.player().sendSystemMessage(Component.literal(result));
        });
        ServerPlayConnectionEvents.JOIN.register((handler, sender, server) -> {
            pending = handler.player;
            ticks = 0;
            stage = 0;
        });
        ServerTickEvents.END_SERVER_TICK.register(server -> {
            if (pending == null) {
                return;
            }
            if (++ticks < 40) {
                return;
            }
            ServerPlayer player = pending;
            ServerLevel level = player.level();
            BlockPos pos = player.blockPosition().offset(2, 0, 0);
            if (stage == 0) {
                level.setBlock(pos, BLOCK.defaultBlockState(), 3);
                stage = 1;
                ticks = 39;
                return;
            }
            pending = null;
            BlockEntity be = level.getBlockEntity(pos);
            if (be != null) {
                player.connection.send(ClientboundBlockEntityDataPacket.create(be));
            }
            ServerPlayNetworking.send(player, new ProbeRequest(pos, "live"));
        });
    }

    static final class ProbeBlock extends Block implements EntityBlock {
        ProbeBlock(BlockBehaviour.Properties properties) {
            super(properties);
        }

        @Override public BlockEntity newBlockEntity(BlockPos pos, BlockState state) {
            return new ProbeBlockEntity(pos, state);
        }
    }

    public static final class ProbeBlockEntity extends BlockEntity {
        ProbeBlockEntity(BlockPos pos, BlockState state) {
            super(TYPE, pos, state);
        }

        @Override protected void saveAdditional(ValueOutput output) {
            output.putInt("marker", 42);
        }

        @Override public CompoundTag getUpdateTag(HolderLookup.Provider registries) {
            return saveCustomOnly(registries);
        }
    }

    public static final class ProbeRequest implements CustomPacketPayload {
        public static final Type<ProbeRequest> TYPE = new Type<>(id("request"));
        public static final StreamCodec<ByteBuf, ProbeRequest> CODEC = StreamCodec.composite(
            BlockPos.STREAM_CODEC, ProbeRequest::pos,
            ByteBufCodecs.STRING_UTF8, ProbeRequest::context,
            ProbeRequest::new);

        private final BlockPos pos;
        private final String context;

        ProbeRequest(BlockPos pos, String context) {
            this.pos = pos;
            this.context = context;
        }

        public BlockPos pos() {
            return pos;
        }

        public String context() {
            return context;
        }

        @Override public Type<? extends CustomPacketPayload> type() {
            return TYPE;
        }
    }

    public static final class ProbeReply implements CustomPacketPayload {
        public static final Type<ProbeReply> TYPE = new Type<>(id("reply"));
        public static final StreamCodec<ByteBuf, ProbeReply> CODEC = StreamCodec.composite(
            ByteBufCodecs.STRING_UTF8, ProbeReply::result, ProbeReply::new);

        private final String result;

        ProbeReply(String result) {
            this.result = result;
        }

        public String result() {
            return result;
        }

        @Override public Type<? extends CustomPacketPayload> type() {
            return TYPE;
        }
    }
}
