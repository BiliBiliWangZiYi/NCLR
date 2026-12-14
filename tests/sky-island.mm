// macOS host test. Optionally supply a path to the installed vanilla client.jar.
// clang++ -std=c++17 -O2 -fobjc-arc tests/sky-island.mm -framework Foundation \
//   -framework ImageIO -framework CoreGraphics -lz -o /tmp/nclr-sky-island
#import "../ios/NCLRSkyIsland.mm"
#include <cassert>

static NSData *render(NSString *path, int w, int h, bool icon = false) {
    CGImageRef image = NCLRCreateSkyIsland(path, w, h, 0, 0, icon);
    assert(image && CGImageGetWidth(image) == w && CGImageGetHeight(image) == h);
    NSData *data = CFBridgingRelease(CGDataProviderCopyData(CGImageGetDataProvider(image)));
    CGImageRelease(image);
    const Pixel *pixels = (const Pixel *)data.bytes;
    assert(data.length == w*h*4);
    assert(pixels[(h/2)*w+w/2].a == 255);
    if (icon) {
        assert(pixels[0].a == 0);
    } else {
        for (int i=0; i<w*h; ++i) assert(pixels[i].a == 255);
        const Pixel sun = pixels[int(h*Landscape::sunY)*w+int(w*Landscape::sunX)];
        assert(sun.r > 230 && sun.g > 210);
        const Pixel sky = pixels[int(h*.87f)*w+int(w*.72f)];
        assert(sky.b > 235 && sky.g > 210 && sky.r < sky.b);
        static_assert(Landscape::anchorX == .20f && Landscape::anchorY == .688f);
        int leaves = 0;
        for (int i=0; i<w/4; ++i) {
            Pixel sample = pixels[int(h*.06f)*w+i];
            if (sample.g > sample.b) ++leaves;
        }
        assert(leaves > w/20);
        const Pixel grass = pixels[int(h*Landscape::anchorY)*w+int(w*Landscape::anchorX)];
        assert(grass.g > grass.b && grass.g > grass.r);
    }
    return data;
}

// The renderer extends into the sidebar and status area without moving the
// avatar, grass, or sun in the original content rectangle.
static void checkFullScene(NSString *path, int width, int height, int top) {
    constexpr int left = 228;
    int w = width - left, h = height - top;
    NSData *old = render(path, w, h);
    CGImageRef image = NCLRCreateSkyIsland(path, width, height, left, top, false);
    assert(image && CGImageGetWidth(image) == width && CGImageGetHeight(image) == height);
    NSData *data = CFBridgingRelease(CGDataProviderCopyData(CGImageGetDataProvider(image)));
    CGImageRelease(image);
    const Pixel *pixels = (const Pixel *)data.bytes;
    int foliage = 0, terrain = 0;
    for (int y = 0; y < height; ++y) {
        for (int x = 0; x < width; ++x) {
            Pixel p = pixels[y*width+x];
            assert(p.a == 255);
            if (x < left && y < height/3 && p.g > p.b) ++foliage;
            if (x < left && y > height/2 && p.b < 180) ++terrain;
        }
    }
    assert(foliage > 200 && terrain > 200);
    const Pixel *base = (const Pixel *)old.bytes;
    int changed = 0;
    for (int y = 0; y < h; ++y)
        for (int x = 0; x < w; ++x)
            changed += memcmp(&base[y*w+x], &pixels[(y+top)*width+left+x], sizeof(Pixel)) != 0;
    // Subpixel rounding can change a few texels at block boundaries.
    assert(changed < w*h/1000);
}

int main(int argc, char **argv) {
    @autoreleasepool {
        NSString *path = [NSTemporaryDirectory() stringByAppendingPathComponent:NSUUID.UUID.UUIDString];
        assert(!NCLRCreateSkyIsland(path, 0, 100, 0, 0, NO));
        assert(!NCLRCreateSkyIsland(path, 8192, 8192, 0, 0, NO));
        assert(!NCLRCreateSkyIsland(path, 640, 320, 640, 0, NO));
        checkFullScene(path, 844, 390, 0);
        checkFullScene(path, 1024, 768, 24);
        NSData *fallback = render(path, 640, 360);
        render(path, 128, 128, true);
        render(path, 640, 600);
        render(path, 1920, 960);
        NSMutableData *broken = [NSMutableData dataWithLength:100];
        uint8_t *end = (uint8_t *)broken.mutableBytes + 78;
        memcpy(end, "PK\x05\x06", 4);
        memset(end+16, 0xff, 4);
        assert([broken writeToFile:path atomically:YES]);
        assert([fallback isEqual:render(path, 640, 360)]);
        [NSFileManager.defaultManager removeItemAtPath:path error:nil];
        if (argc > 1) {
            NSString *jar = @(argv[1]);
            Atlas atlas;
            atlas.load(jar);
            for (bool found : atlas.loaded) assert(found);
            NSData *scene = render(jar, 640, 360);
            assert(![scene isEqual:fallback]);
            assert([scene isEqual:render(jar, 640, 360)]);
            render(jar, 128, 128, true);
            checkFullScene(jar, 951, 669, 0);
            checkFullScene(jar, 1194, 834, 24);
            printf("All %d block textures loaded and rendering is deterministic.\n", TileCount);
        }
        puts("SkyIsland render checks passed.");
    }
}
