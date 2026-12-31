import net.minecraft.server.MinecraftServer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(MinecraftServer.class)
public class ServerTickMixin {
    @Inject(method = "tickServer", at = @At("HEAD"))
    private void serverguest$onTick(MinecraftServer server, CallbackInfo ci) {
        ServerGuest.mixinTick();
    }
}
