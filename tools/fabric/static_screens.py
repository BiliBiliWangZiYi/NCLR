"""Build a private, synthetic container JAR and check the Rust extractor.

Run with --horizon pointing at a fresh prepared tree. Requires javac on PATH.
The tiny compile-only type stubs never enter the JAR or execute.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import zipfile

SOURCES = {
'net.minecraft.world.Container': 'public interface Container {}',
'net.minecraft.world.entity.player.Inventory': 'public class Inventory implements net.minecraft.world.Container {}',
'net.minecraft.world.inventory.MenuType': 'public class MenuType {}',
'net.minecraft.world.inventory.Slot': 'public class Slot {public Slot(net.minecraft.world.Container backing,int slot,int x,int y){}}',
'net.minecraft.world.inventory.AbstractContainerMenu': '''public class AbstractContainerMenu {
 public AbstractContainerMenu(MenuType t,int w){}
 protected Slot addSlot(Slot slot){return slot;}
 protected void addStandardInventorySlots(net.minecraft.world.Container inv,int x,int y){}
}''',
'net.minecraft.client.gui.screens.inventory.AbstractContainerScreen': '''public class AbstractContainerScreen {
 protected int imageWidth,imageHeight,leftPos,topPos;
 public AbstractContainerScreen(Object m){}
}''',
'net.minecraft.core.registries.BuiltInRegistries': 'public class BuiltInRegistries { public static Object MENU; }',
'net.minecraft.core.Registry': 'public class Registry {public static <T> T register(Object reg, String path, T entry){return entry;}}',
'lab.Relay': '''import net.minecraft.world.Container;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.inventory.*;
import net.minecraft.client.gui.screens.inventory.AbstractContainerScreen;
import net.minecraft.core.Registry;
import net.minecraft.core.registries.BuiltInRegistries;
class Relay {
    static final MenuType MYSTERY = Registry.register(BuiltInRegistries.MENU,"sample:relay_box",new MenuType());
    static class Box extends AbstractContainerMenu {
        private final Container inputs;
        Box(int win,Inventory inv,Container box){
            super(MYSTERY,win);
            this.inputs=box;
            addSlot(new Slot(this.inputs,1,147,21));
            addSlot(new Slot(this.inputs,0,13,36));
            addStandardInventorySlots(inv,20,101);
        }
    }
    // Never infer a partial interface from a conditional addSlot.
    static final MenuType VARIABLE = Registry.register(BuiltInRegistries.MENU,"sample:variable",new MenuType());
    static class Variable extends AbstractContainerMenu {
        Variable(int win,Inventory inv,Container box,boolean extra){
            super(VARIABLE,win);
            addSlot(new Slot(box,0,12,23));
            if(extra) addSlot(new Slot(box,1,50,23));
            addStandardInventorySlots(inv,8,84);
        }
    }
    static class ConditionalPanel extends AbstractContainerScreen {
        ConditionalPanel(Variable box){super(box);}
    }
    static class Panel extends AbstractContainerScreen {
        static String id(String namespace,String file){return namespace+":"+file;}
        static String TEXTURE=id("sample","textures/gui/different_name.png");
        Panel(Box box){super(box);imageWidth=202;imageHeight=187;}
        void blit(String t,int x,int y,float u,float v,int w,int h,int tw,int th){}
        void renderBg(){blit(TEXTURE,leftPos,topPos,0,0,imageWidth,imageHeight,512,256);}
    }
    // A second menu in the same namespace, registered by a callback.
    static final MenuType OTHER = new MenuType();
    static String id(String path){return "sample:"+path;}
    static void register(java.util.function.BiConsumer<MenuType,String> consumer){
        consumer.accept(OTHER,id("storage"));
    }
    static class Bin extends AbstractContainerMenu {
        Bin(int win,Inventory inv,Container box){
            super(OTHER,win);
            addSlot(new Slot(box,0,54,25));
            addStandardInventorySlots(inv,8,84);
        }
    }
    static class StoragePanel extends AbstractContainerScreen {
        static String BACKGROUND=id("textures/gui/container/plain.png");
        StoragePanel(Bin menu){super(menu);}
        void blit(String t,int x,int y,float u,float v,int w,int h,int tw,int th){}
        void extractBackground(){blit(BACKGROUND,leftPos,topPos,0,0,imageWidth,imageHeight,256,256);}
    }
}'''
}


def check(folder, horizon):
    files = []
    for name, src in SOURCES.items():
        path = folder / (name.replace(".", "/") + ".java")
        path.parent.mkdir(exist_ok=True, parents=True)
        path.write_text("package " + name.rsplit(".", 1)[0] + ";\n" + src)
        files.append(path)
    subprocess.run(["javac", "-proc:none", "-d", folder, *files], check=True)
    jar = folder / "fixture.jar"
    with zipfile.ZipFile(jar, "w") as out:
        for path in sorted((folder / "lab").glob("*.class")):
            out.write(path, path.relative_to(folder))
    env = dict(os.environ, NCLR_UI_JAR=str(jar), NCLR_UI_NAMESPACE="sample")
    run = subprocess.run(["cargo", "test", "--offline", "-p", "hzr-export-models",
                          "--lib", "inspect_jar_screens", "--", "--ignored", "--nocapture"],
                         cwd=horizon, env=env, text=True, stdout=subprocess.PIPE, check=True)
    result, _ = json.JSONDecoder().raw_decode(run.stdout[run.stdout.index("{"):])
    expected = {
        "sample:relay_box": {
            "size": [202, 187], "inventory": [20, 101], "slots": [[147, 21], [13, 36]],
            "texture": "sample:textures/gui/different_name.png", "sheet": [512, 256],
            "hide_labels": False,
        },
        "sample:storage": {
            "size": [176, 166], "inventory": [8, 84], "slots": [[54, 25]],
            "texture": "sample:textures/gui/container/plain.png", "sheet": [256, 256],
            "hide_labels": False,
        },
    }
    if result != expected:
        raise RuntimeError(f"unexpected extracted screens: {result}")
    print("PASS two menus, custom dimensions, unrelated names, reversed slot order, conditional menu rejected")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--horizon", required=True, type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        check(Path(directory).resolve(), args.horizon.resolve())
