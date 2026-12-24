// Test-only Fabric 26.3 initializer. Both servers load the exact same JAR.
package lab;

import com.mojang.serialization.Codec;
import net.fabricmc.api.ModInitializer;
import net.minecraft.core.Registry;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.codec.ByteBufCodecs;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockBehaviour;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.StateDefinition;
import net.minecraft.world.level.block.state.properties.BlockStateProperties;
import net.minecraft.world.level.block.state.properties.IntegerProperty;

public final class PlainCargo implements ModInitializer {
    private static final DataComponentType<Integer> MILES = DataComponentType.<Integer>builder()
            .persistent(Codec.INT).networkSynchronized(ByteBufCodecs.VAR_INT).build();
    private static final DataComponentType<Boolean> LOADED = DataComponentType.<Boolean>builder()
            .persistent(Codec.BOOL).networkSynchronized(ByteBufCodecs.BOOL).build();

    private static Identifier id(String path) {
        return Identifier.fromNamespaceAndPath("plaincargo", path);
    }

    // Deliberately declare in a different order from the model selectors
    // and from StateDefinition's alphabetic order.
    static final class Gauge extends Block {
        static final IntegerProperty LEVEL = IntegerProperty.create("level", 0, 2);

        Gauge(BlockBehaviour.Properties properties) { super(properties); }

        @Override
        protected void createBlockStateDefinition(StateDefinition.Builder<Block, BlockState> builder) {
            builder.add(BlockStateProperties.POWERED, LEVEL, BlockStateProperties.HORIZONTAL_FACING);
        }
    }

    static final class Sensor extends Block {
        Sensor(BlockBehaviour.Properties properties) { super(properties); }

        @Override
        protected void createBlockStateDefinition(StateDefinition.Builder<Block, BlockState> builder) {
            builder.add(BlockStateProperties.POWERED, BlockStateProperties.LIT);
        }
    }

    private static void box(String name) {
        var blockKey = ResourceKey.create(Registries.BLOCK, id(name));
        var itemKey = ResourceKey.create(Registries.ITEM, id(name));
        var properties = BlockBehaviour.Properties.of().setId(blockKey);
        Block block = switch (name) {
            case "gauge" -> new Gauge(properties);
            case "sensor" -> new Sensor(properties);
            default -> new Block(properties);
        };
        Registry.register(BuiltInRegistries.BLOCK, blockKey, block);
        Registry.register(BuiltInRegistries.ITEM, itemKey,
                new BlockItem(block, new Item.Properties().setId(itemKey).useBlockDescriptionPrefix()));
    }

    private static void item(String name) {
        var key = ResourceKey.create(Registries.ITEM, id(name));
        Registry.register(BuiltInRegistries.ITEM, key, new Item(new Item.Properties().setId(key).stacksTo(1)));
    }

    private static void miles() {
        Registry.register(BuiltInRegistries.DATA_COMPONENT_TYPE,
                Identifier.fromNamespaceAndPath("plaincargo", "miles"), MILES);
    }

    private static void loaded() {
        Registry.register(BuiltInRegistries.DATA_COMPONENT_TYPE,
                Identifier.fromNamespaceAndPath("plaincargo", "loaded"), LOADED);
    }

    @Override
    public void onInitialize() {
        if ("reverse".equals(System.getenv("NCLR_TEST_ORDER"))) {
            loaded();
            miles();
            item("parcel");
            box("zinc");
            box("sensor");
            box("gauge");
            item("ticket");
            box("amber");
        } else {
            miles();
            loaded();
            box("amber");
            item("ticket");
            box("gauge");
            box("sensor");
            box("zinc");
            item("parcel");
        }
        System.out.printf("PlainCargo ticket=%d zinc=%d miles=%d%n",
                BuiltInRegistries.ITEM.getId(BuiltInRegistries.ITEM.getValue(id("ticket"))),
                BuiltInRegistries.BLOCK.getId(BuiltInRegistries.BLOCK.getValue(id("zinc"))),
                BuiltInRegistries.DATA_COMPONENT_TYPE.getId(MILES));
    }
}
