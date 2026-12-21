// Test-only Fabric 26.3 fixture. The wire order intentionally alternates
// player slots and desk slots. The next window uses a different size.
package lab;

import net.fabricmc.api.ModInitializer;
import net.fabricmc.fabric.api.menu.v1.ExtendedMenuProvider;
import net.fabricmc.fabric.api.menu.v1.ExtendedMenuType;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Registry;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.chat.Component;
import net.minecraft.network.codec.ByteBufCodecs;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.SimpleContainer;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockBehaviour;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.BlockHitResult;

public final class ParcelDesk implements ModInitializer {
    static final ExtendedMenuType<DeskMenu, Integer> TYPE =
        new ExtendedMenuType<>(DeskMenu::new, ByteBufCodecs.VAR_INT);

    static Identifier id(String key) {
        return Identifier.fromNamespaceAndPath("parceldesk", key);
    }

    @Override public void onInitialize() {
        Registry.register(BuiltInRegistries.MENU, id("dispatch"), TYPE);
        var block = ResourceKey.create(Registries.BLOCK, id("counter"));
        Registry.register(BuiltInRegistries.BLOCK, block,
            new Counter(BlockBehaviour.Properties.of().setId(block)));
        for (String key : new String[]{"postage", "receipt"}) {
            var item = ResourceKey.create(Registries.ITEM, id(key));
            Registry.register(BuiltInRegistries.ITEM, item,
                new Item(new Item.Properties().setId(item).stacksTo(1)));
        }
    }

    static final class Counter extends Block {
        private int opens;
        Counter(BlockBehaviour.Properties properties) { super(properties); }

        @Override protected InteractionResult useWithoutItem(BlockState state, Level level,
                BlockPos pos, Player player, BlockHitResult hit) {
            if (player instanceof ServerPlayer server) {
                final int count = ++opens % 2 == 1 ? 5 : 3;
                server.openMenu(new ExtendedMenuProvider<Integer>() {
                    public Integer getScreenOpeningData(ServerPlayer p) { return count; }
                    public Component getDisplayName() { return Component.literal("Dispatch"); }
                    public DeskMenu createMenu(int id, Inventory inventory, Player p) {
                        return new DeskMenu(id, inventory, count);
                    }
                });
                System.out.println("Desk opened with " + count + " positions");
            }
            return InteractionResult.SUCCESS;
        }
    }

    static final class DeskMenu extends AbstractContainerMenu {
        DeskMenu(int id, Inventory inventory, Integer size) {
            super(TYPE, id);
            int n = size;
            SimpleContainer desk = new SimpleContainer(n);
            for (int i = 0; i < 36; i++) {
                int row = i < 9 ? 58 : (i / 9 - 1) * 18;
                addSlot(new Slot(inventory, i, 8 + i % 9 * 18, 82 + row));
                if (i < n) addSlot(new Slot(desk, n - i - 1, 12 + 21 * i, 29));
            }
        }
        @Override public ItemStack quickMoveStack(Player p, int slot) { return ItemStack.EMPTY; }
        @Override public boolean stillValid(Player p) { return true; }
    }
}
