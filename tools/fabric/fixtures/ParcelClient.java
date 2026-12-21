package lab;

import net.fabricmc.api.ClientModInitializer;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.MenuScreens;
import net.minecraft.client.gui.screens.inventory.AbstractContainerScreen;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.player.Inventory;

public final class ParcelClient implements ClientModInitializer {
    @Override public void onInitializeClient() {
        MenuScreens.register(ParcelDesk.TYPE, DeskScreen::new);
    }
    static final class DeskScreen extends AbstractContainerScreen<ParcelDesk.DeskMenu> {
        DeskScreen(ParcelDesk.DeskMenu menu, Inventory inventory, Component title) {
            super(menu, inventory, title);
        }
        @Override public void extractRenderState(GuiGraphicsExtractor g, int x, int y, float delta) {
            g.fill(leftPos + 10, topPos + 15, leftPos + 156, topPos + 19, 0xff215c40);
        }
    }
}
