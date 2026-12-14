#import "NCLRSkyIsland.h"
#import <ImageIO/ImageIO.h>
#include <algorithm>
#include <cmath>
#include <vector>
#include <zlib.h>

namespace {
using std::min;
using std::max;
struct Vec {
    float x, y, z;
    Vec operator+(Vec b) const { return {x+b.x, y+b.y, z+b.z}; }
    Vec operator-(Vec b) const { return {x-b.x, y-b.y, z-b.z}; }
    Vec operator*(Vec b) const { return {x*b.x, y*b.y, z*b.z}; }
    Vec operator*(float t) const { return {x*t, y*t, z*t}; }
};
float sat(float x) { return std::clamp(x,0.f,1.f); }
Vec mix(Vec a, Vec b, float t) { return a+(b-a)*sat(t); }
float sq(float a) { return a*a; }
float noise(int x, int y) {
    uint32_t n = uint32_t(x)*0x9e3779b1u + uint32_t(y)*0x85ebca77u;
    n ^= n>>16; n *= 0x7feb352du; n ^= n>>15;
    return (n & 65535) / 65535.f;
}
struct Pixel {
    uint8_t r,g,b,a;
    Vec rgb() const { return {float(r),float(g),float(b)}; }
};
Pixel pack(Vec v) {
    auto byte = [](float x){ return uint8_t(std::clamp(x,0.f,255.f)); };
    return {byte(v.x),byte(v.y),byte(v.z),255};
}

enum Tile { Rock, Soil, Lawn, Edge, Fringe, Bark, Leaf, Grass, Daisy, Poppy, TileCount };
NSString *const names[] = {@"stone", @"dirt", @"grass_block_top", @"grass_block_side",
    @"grass_block_side_overlay", @"oak_log", @"oak_leaves", @"short_grass", @"oxeye_daisy", @"poppy"};

// Read only the named block PNGs. No extraction, class loading or whole-JAR decompression.
uint16_t u16(const uint8_t *p) { return p[0] | (p[1]<<8); }
uint32_t u32(const uint8_t *p) { return u16(p) | (uint32_t(u16(p+2))<<16); }
NSData *readPNG(NSData *archive, const uint8_t *entry) {
    size_t pos = u32(entry+42), size = u32(entry+24), compressed = u32(entry+20);
    if (pos+30 > archive.length || !size || size > 65536 || compressed > 65536) return nil;
    const auto *bytes = (const uint8_t *)archive.bytes;
    if (u32(bytes+pos)!=0x04034b50) return nil;
    pos += 30 + u16(bytes+pos+26) + u16(bytes+pos+28);
    if (pos+compressed > archive.length) return nil;
    NSMutableData *png = [NSMutableData dataWithLength:size];
    if (u16(entry+10)==0 && compressed==size) {
        memcpy(png.mutableBytes,bytes+pos,size);
    } else if (u16(entry+10)==8) {
        z_stream s = {};
        s.next_in = (Bytef *)(bytes+pos);
        s.avail_in = uInt(compressed);
        s.next_out = (Bytef *)png.mutableBytes;
        s.avail_out = uInt(size);
        if (inflateInit2(&s,-MAX_WBITS)!=Z_OK) return nil;
        bool ok = inflate(&s,Z_FINISH)==Z_STREAM_END && s.total_out==size;
        inflateEnd(&s);
        if (!ok) return nil;
    } else return nil;
    const auto *p = (const uint8_t *)png.bytes;
    if (size<24 || memcmp(p,"\x89PNG\r\n\x1a\n",8) || u32(p+16)!=0x10000000 ||
        u32(p+20)!=0x10000000 || crc32(0,p,uInt(size))!=u32(entry+16)) return nil;
    return png;
}

struct Atlas {
    Pixel tex[TileCount][256] = {};
    bool loaded[TileCount] = {};
    void load(NSString *path) {
        NSData *data = [NSData dataWithContentsOfFile:path options:NSDataReadingMappedIfSafe error:nil];
        const auto *p = (const uint8_t *)data.bytes;
        if (data.length<22 || data.length>256*1024*1024) return;
        size_t end = data.length-22;
        while (u32(p+end)!=0x06054b50 || end+22+u16(p+end+20)!=data.length) {
            if (!end || data.length-end>65557) return;
            --end;
        }
        size_t pos = u32(p+end+16);
        if (pos+u32(p+end+12)!=end) return;
        constexpr char prefix[] = "assets/minecraft/textures/block/";
        constexpr size_t len = sizeof(prefix)-1;
        for (int i=0; i<u16(p+end+10) && pos+46<=end; ++i) {
            const auto *e = p+pos;
            if (u32(e)!=0x02014b50) return;
            size_t n = u16(e+28);
            pos += 46+n+u16(e+30)+u16(e+32);
            if (pos>end || n<=len || n>len+64 || memcmp(e+46,prefix,len)) continue;
            for (int t=0; t<TileCount; ++t) {
                const char *name = names[t].UTF8String;
                if (loaded[t] || n!=len+strlen(name)+4 || memcmp(e+46+len,name,n-len-4) ||
                    memcmp(e+46+n-4,".png",4)) continue;
                NSData *png = readPNG(data,e);
                if (!png) continue;
                auto src = CGImageSourceCreateWithData((__bridge CFDataRef)png,nullptr);
                if (!src) continue;
                auto image = CGImageSourceCreateImageAtIndex(src,0,nullptr);
                CFRelease(src);
                if (!image) continue;
                auto cs = CGColorSpaceCreateDeviceRGB();
                auto ctx = CGBitmapContextCreate(tex[t],16,16,8,64,cs,kCGImageAlphaPremultipliedLast);
                CGColorSpaceRelease(cs);
                if (ctx) {
                    CGContextDrawImage(ctx,CGRectMake(0,0,16,16),image);
                    CGContextRelease(ctx);
                    loaded[t] = true;
                }
                CGImageRelease(image);
            }
        }
    }
    Pixel sample(Tile t, int u, int v) const {
        u &= 15; v &= 15;
        if (loaded[t]) return tex[t][v*16+u];
        const float r = noise(u,v);
        if (t==Edge) t = v<3+int(noise(u,1)*3) ? Lawn : Soil;
        if (t==Fringe || (t==Leaf && r<.28f)) return {};
        if (t>=Grass) {
            if (t!=Grass && sq(u-8)+sq(v-6)<10) return pack(t==Daisy ? Vec{255,239,196}:Vec{235,70,30});
            if (t==Grass ? (v<3+noise(u,0)*10 || noise(u,9)<.5f) : (u!=8 || v<6)) return {};
            return pack({120,164,62});
        }
        Vec base = t==Bark ? Vec{104,78,48}*(.68f+noise(u,0)*.6f) :
                   t==Soil ? Vec{133,94,64} : t==Rock ? Vec{128,128,128} : Vec{168,168,168};
        return pack(base*(.8f+.4f*r));
    }
};

struct Landscape {
    int w,h,left,top;
    int contentWidth() const { return w-left; }
    int contentHeight() const { return h-top; }
    std::vector<Pixel> pixels;
    Landscape(int width,int height,int insetX,int insetY)
        : w(width),h(height),left(insetX),top(insetY),pixels(w*h) {}
    Pixel &at(int x,int y) { return pixels[y*w+x]; }
    static constexpr float sunX=.456f, sunY=.440f;
    static constexpr float anchorX=.20f, anchorY=.688f;

    void sky() {
        float diameter=min(contentWidth(),contentHeight())*.104f;
        for (int j=0; j<h; ++j) {
            float y=max(0.f,float(j-top)/contentHeight());
            Vec sky=mix({64,163,241},{205,240,255},y*(1.52f-.52f*y));
            float dy=(j-top-contentHeight()*sunY)/diameter;
            for (int i=0; i<w; ++i) {
                float dx=(i-left-contentWidth()*sunX)/diameter;
                // Soft atmospheric scattering around a square solar disc.
                float distance=sq(dx)+sq(dy);
                float bloom=.68f/(1.f+1.7f*distance)+.32f/(1.f+.11f*distance);
                Vec c=mix(sky,{255,255,239},bloom);
                float edge=max(fabsf(dx),fabsf(dy));
                at(i,j)=pack(mix(c,{255,255,246},.5f+(.5f-edge)*diameter));
            }
        }
    }
};

// Orthographic voxel pass. The camera looks down the negative octant.
// World (0.5,0,0.5) is the foot anchor shared with the interactive skin view.
struct Island {
    const Atlas &atlas;
    bool icon;
    int canopyBase;
    int block(int x,int y,int z) const {
        if (icon) return x==0 && z==0 && y==-1 ? Lawn : -1;
        if (y>=canopyBase && y<=canopyBase+2 && x>=-5 && x<=0 && z>=-3 && z<=1) {
            int distance=abs(x+2)+abs(z+1);
            if (distance<=2 || (distance==3 && noise(x+y,z)>.35f)) return Leaf;
        }
        if (x==-2 && z==-1 && y>=0 && y<=canopyBase) return Bark;
        // Keep the original stepped shoreline. Taper its underside into a floating island.
        if (y>=0 || z>1 || z< -3 || x< -3 || y< -3) return -1;
        if (x==-3 && (z==1 || z==-3)) return -1;
        if (y==-3 && (x< -2 || x> -1 || z< -1 || z>0)) return -1;
        int edge=z==1 ? -1 : z==0 ? 0 : z==-1 ? 0 : -2;
        if (x>edge+1) return -1;
        int top=x>edge ? -2 : -1;
        if (y>top) return -1;
        if (y==top) return Lawn;
        return y==top-1 && noise(x,z)>.57f ? Soil : Rock;
    }
    Vec shade(Vec albedo, Vec pos, int axis, int tile, float u, float v) const {
        // Incoming sunlight, cool hemispheric fill, neighbouring block occlusion.
        float direct=axis==0 ? .92f : axis==1 ? .78f : .04f;
        float visibility=1, occlusion=0;
        if (!icon && tile!=Leaf) {
            Vec ray=pos+Vec{.01f,.012f,.01f};
            for (int i=0;i<13;++i) {
                ray=ray+Vec{.14f,.122f,-.29f};
                int b=block(floorf(ray.x),floorf(ray.y),floorf(ray.z));
                if (b>=0) { visibility=b==Leaf ? visibility*.72f : .08f; if (b!=Leaf) break; }
            }
            if (axis==1) {
                int x=floorf(pos.x),y=floorf(pos.y+.01f),z=floorf(pos.z);
                if (block(x-1,y,z)>=0) occlusion+=sat(1-u*2);
                if (block(x,y,z-1)>=0) occlusion+=sat(1-v*2);
                float dx=pos.x-.5f,dz=pos.z-.5f;
                if (y==0) {
                    occlusion+=sat(1-4*dx*dx-12*dz*dz);
                    visibility*=1-.85f*sat(2-13*sq(dx+.48f*dz)-1.3f*dz*dz);
                }
            }
        }
        float sky=axis==1 ? 1.f : .74f;
        Vec ambient=Vec{.64f,.71f,.98f}*(sky*(1-.48f*sat(occlusion)));
        Vec sun=Vec{1.16f,.81f,.33f}*(direct*visibility);
        if (tile==Leaf) {
            float rim=sat(.65f+pos.x*.21f-pos.z*.13f+noise(int(u*16),int(v*16))*.45f);
            sun=Vec{1.5f,1.02f,.29f}*(rim*(axis==0 ? 1.15f : .62f));
        }
        return albedo*(ambient+sun)+Vec{20,19,38}*(icon ? .2f : .85f);
    }

    Pixel trace(Vec p, Pixel bg) const {
        constexpr Vec eye={.364f,.24f,.9f};
        int x=floorf(p.x),y=floorf(p.y),z=floorf(p.z);
        for (int i=0;i<18;++i) {
            float tx=(p.x-x)/eye.x, ty=(p.y-y)/eye.y, tz=(p.z-z)/eye.z;
            int axis=tx<ty && tx<tz ? 0 : ty<tz ? 1 : 2;
            p=p-eye*min(tx,min(ty,tz));
            if (axis==0) --x; else if (axis==1) --y; else --z;
            if (z< -3 || y< -5) break;
            int t=block(x,y,z);
            if (t<0) continue;
            float u=axis==0 ? 1-(p.z-z) : p.x-x, v=axis==1 ? p.z-z : 1-(p.y-y);
            int a=std::clamp(int(16*u),0,15), b=std::clamp(int(16*v),0,15);
            if (t==Lawn && axis!=1) t=Edge;
            Pixel pixel=atlas.sample(Tile(t),a,b);
            if (pixel.a<128) continue;
            Vec base=pixel.rgb();
            if (t==Edge) {
                Pixel overlay=atlas.sample(Fringe,a,b);
                if (overlay.a>128) { base=overlay.rgb(); t=Lawn; }
                else if (!atlas.loaded[t] && b<4) t=Lawn;
            }
            if (t==Lawn) base=base*Vec{.62f,.91f,.28f};
            if (t==Leaf) base=base*Vec{.53f,.79f,.19f};
            return pack(shade(base,p,axis,t,u,v));
        }
        return bg;
    }
    void draw(Landscape &scene) const {
        int w=scene.w,h=scene.h;
        float scale=icon ? h*.59f : min(scene.contentHeight()*.164f,scene.contentWidth()*.112f);
        float cx=icon ? w*.5f : scene.left+scene.contentWidth()*Landscape::anchorX;
        float cy=icon ? h*.5f : scene.top+scene.contentHeight()*Landscape::anchorY;
        const Vec origin=Vec{.5f,icon ? -.5f : 0,.5f}+Vec{.364f,.24f,.9f}*5.f;
        for (int j=0;j<h;++j) {
            float v=(cy-j)/scale;
            for (int i=max(0,int(cx-6.f*scale));i<w && i<cx+2.6f*scale;++i) {
                float u=(i-cx)/scale;
                Vec p=origin+Vec{.927f,0,-.375f}*u+Vec{-.09f,.971f,-.2225f}*v;
                Pixel &px=scene.at(i,j);
                px=trace(p,px);
            }
        }
        if (icon) return;
        auto plant=[&](float x,float y,float size,Tile t) {
            int left=int(cx+(x-size*.5f)*scale),bottom=int(cy+y*scale),s=int(size*scale);
            for (int j=0;j<s;++j) for (int i=0;i<s;++i) {
                int u=left+i,v=bottom-s+j;
                if (u<0 || u>=w || v<0 || v>=h) continue;
                Pixel pixel=atlas.sample(t,i*16/s,j*16/s);
                if (pixel.a<128) continue;
                Vec c=pixel.rgb();
                if (t==Grass) c=c*Vec{.8f,.94f,.23f};
                scene.at(u,v)=pack(c*Vec{1.45f,1.14f,.81f}*(1.36f-.65f*j/s)+Vec{15,13,29});
            }
        };
        plant(-1.42f,0,.63f,Grass);
        plant(-1.16f,.03f,.56f,Daisy);
        plant(-.83f,.06f,.47f,Poppy);
        plant(-.63f,.1f,.39f,Grass);
        plant(.72f,-.15f,.5f,Grass);
        plant(.96f,-.16f,.39f,Daisy);
        plant(1.55f,.84f,.66f,Grass);
        plant(1.31f,.87f,.46f,Daisy);
    }
};
} // namespace

CGImageRef NCLRCreateSkyIsland(NSString *clientJar,int width,int height,int left,int top,BOOL icon) {
    if (width<16 || height<16 || width>2560 || height>1600) return nullptr;
    if (left<0 || top<0 || left>=width || top>=height) return nullptr;
    Atlas atlas;
    atlas.load(clientJar);
    Landscape scene(width,height,left,top);
    if (!icon) scene.sky();
    // Narrow iPad windows fit fewer horizontal blocks. Keep the crown above the avatar.
    Island{atlas, static_cast<bool>(icon), scene.contentWidth() < scene.contentHeight() * 1.22f ? 4 : 3}.draw(scene);
    auto cs=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    auto data=CFDataCreate(nullptr,(const UInt8 *)scene.pixels.data(),width*height*4);
    auto provider=CGDataProviderCreateWithCFData(data);
    auto result=CGImageCreate(width,height,8,32,width*4,cs,kCGImageAlphaPremultipliedLast,
                             provider,nullptr,false,kCGRenderingIntentDefault);
    CGDataProviderRelease(provider);
    CFRelease(data);
    CGColorSpaceRelease(cs);
    return result;
}
