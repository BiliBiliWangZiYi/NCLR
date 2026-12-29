// Test-only Fabric 26.3 client fixture for BlockLookupProbe.
package lab;

import net.fabricmc.api.ClientModInitializer;
import net.fabricmc.fabric.api.client.networking.v1.ClientPlayNetworking;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.Level;

public final class BlockLookupClient implements ClientModInitializer {
    @Override public void onInitializeClient() {
        ClientPlayNetworking.registerGlobalReceiver(BlockLookupProbe.ProbeRequest.TYPE,
            (payload, context) -> {
                BlockPos pos = payload.pos();
                Level level = context.player().level();
                String ctx = payload.context();
                String be = BlockLookupProbe.LOOKUP_BE.find(level, pos, ctx);
                String block = BlockLookupProbe.LOOKUP_BLOCK.find(level, pos, ctx);
                Object self = BlockLookupProbe.LOOKUP_SELF.find(level, pos, ctx);
                String fallback = BlockLookupProbe.LOOKUP_FALLBACK.find(level, pos, ctx);
                String selfText = self == null ? "null"
                    : (self instanceof BlockLookupProbe.ProbeBlockEntity
                        ? "self:" + ((BlockLookupProbe.ProbeBlockEntity) self).getBlockPos().getX()
                        : "wrong");
                ClientPlayNetworking.send(new BlockLookupProbe.ProbeReply(
                    be + "|" + block + "|" + selfText + "|" + fallback));
            });
    }
}
