#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>
#include <cstdio>
#include <cstdint>
#include <vector>

static void hr(const char* stage, HRESULT value) {
    std::printf("{\"type\":\"setup\",\"stage\":\"%s\",\"hresult\":\"%08lx\"}\n",stage,(unsigned long)value);
}
static HRESULT pattern(IDirectDrawSurface3* surface) {
    DDSURFACEDESC desc={}; desc.dwSize=sizeof(desc);
    HRESULT value=surface->Lock(nullptr,&desc,DDLOCK_WAIT|DDLOCK_WRITEONLY,nullptr);
    if(FAILED(value))return value;
    for(int y=0;y<480;y++)for(int x=0;x<640;x++)
        static_cast<uint8_t*>(desc.lpSurface)[y*desc.lPitch+x]=1+(x+y*7)%251;
    return surface->Unlock(desc.lpSurface);
}
static HRESULT pixels(IDirectDrawSurface3* surface,std::vector<uint8_t>& result) {
    DDSURFACEDESC desc={}; desc.dwSize=sizeof(desc);
    HRESULT value=surface->Lock(nullptr,&desc,DDLOCK_WAIT|DDLOCK_READONLY,nullptr);
    if(FAILED(value))return value;
    result.resize(640*480);
    for(int y=0;y<480;y++)for(int x=0;x<640;x++)
        result[y*640+x]=static_cast<uint8_t*>(desc.lpSurface)[y*desc.lPitch+x];
    return surface->Unlock(desc.lpSurface);
}
int main() {
    std::printf("{\"type\":\"method\",\"pointerBits\":%zu,\"flags\":16778240,\"description\":\"Modern Windows DirectDrawCreate; NULL/DDSCL_NORMAL; IDirectDrawSurface3 explicit 8-bit system-memory offscreen surface. No HWND, primary surface, display change, original game or GUI. Original 00458E40 color-fill flags 0x01000400 and raw LTRB arguments.\"}\n",sizeof(void*)*8);
    IDirectDraw* draw=nullptr; HRESULT value=DirectDrawCreate(nullptr,&draw,nullptr);hr("DirectDrawCreate",value);if(FAILED(value))return 1;
    value=draw->SetCooperativeLevel(nullptr,DDSCL_NORMAL);hr("SetCooperativeLevel",value);if(FAILED(value)){draw->Release();return 2;}
    DDSURFACEDESC desc={};desc.dwSize=sizeof(desc);desc.dwFlags=DDSD_CAPS|DDSD_WIDTH|DDSD_HEIGHT|DDSD_PIXELFORMAT;
    desc.dwWidth=640;desc.dwHeight=480;desc.ddsCaps.dwCaps=DDSCAPS_OFFSCREENPLAIN|DDSCAPS_SYSTEMMEMORY;
    desc.ddpfPixelFormat.dwSize=sizeof(DDPIXELFORMAT);desc.ddpfPixelFormat.dwFlags=DDPF_RGB|DDPF_PALETTEINDEXED8;desc.ddpfPixelFormat.dwRGBBitCount=8;
    IDirectDrawSurface* initial=nullptr;value=draw->CreateSurface(&desc,&initial,nullptr);hr("CreateSurface",value);if(FAILED(value)){draw->Release();return 3;}
    IDirectDrawSurface3* surface=nullptr;value=initial->QueryInterface(IID_IDirectDrawSurface3,reinterpret_cast<void**>(&surface));initial->Release();hr("QueryInterface",value);
    if(FAILED(value)){draw->Release();return 4;}
    struct Case{const char* name;RECT rect;};
    Case cases[]={{"enemy-first",{16,23,17,33}},{"enemy-last-width60",{16,23,76,33}},
        {"player-first-width100-reversed",{531,23,522,33}},{"player-last-width100-reversed",{630,23,621,33}},
        {"player-cooldown",{474,45,623,56}},{"enemy-cooldown",{15,45,162,56}},
        {"zero-width",{100,23,100,33}},{"zero-height",{16,23,76,23}}};
    int errors=0;
    for(auto item:cases) {
        value=pattern(surface);if(FAILED(value)){hr("pattern",value);errors++;break;}
        DDBLTFX effects={};effects.dwSize=sizeof(effects);effects.dwFillColor=0;
        HRESULT filled=surface->Blt(&item.rect,nullptr,nullptr,0x01000400,&effects);
        std::vector<uint8_t> result;value=pixels(surface,result);if(FAILED(value)){hr("read",value);errors++;break;}
        int changed=0,mismatches=0;bool valid=item.rect.left<item.rect.right&&item.rect.top<item.rect.bottom;
        for(int y=0;y<480;y++)for(int x=0;x<640;x++) {
            int original=1+(x+y*7)%251;
            bool inside=valid&&x>=item.rect.left&&x<item.rect.right&&y>=item.rect.top&&y<item.rect.bottom;
            changed+=result[y*640+x]!=original;
            mismatches+=result[y*640+x]!=(inside?0:original);
        }
        errors+=mismatches!=0;
        std::printf("{\"type\":\"fill\",\"name\":\"%s\",\"rect\":[%ld,%ld,%ld,%ld],\"hresult\":\"%08lx\",\"succeeded\":%s,\"changedPixels\":%d,\"mismatches\":%d}\n",item.name,item.rect.left,item.rect.top,item.rect.right,item.rect.bottom,(unsigned long)filled,SUCCEEDED(filled)?"true":"false",changed,mismatches);
        std::fflush(stdout);
    }
    surface->Release();draw->Release();
    std::printf("{\"type\":\"result\",\"passed\":%s}\n",errors==0?"true":"false");
    return errors==0?0:5;
}
