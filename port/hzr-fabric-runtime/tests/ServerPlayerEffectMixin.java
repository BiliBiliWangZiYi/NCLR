import net.minecraft.server.level.ServerPlayer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(ServerPlayer.class)
public class ServerPlayerEffectMixin {
    @Inject(method = "hasEffect", at = @At("RETURN"), cancellable = true)
    private void serverguest$onHasEffect(CallbackInfoReturnable<Boolean> cir) {
        ServerGuest.overrideEffect(cir);
    }
}
