#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>
#include <cstdio>
#include <cstdint>
#include <vector>

static void result(const char* stage, HRESULT hr) {
    std::printf("{\"type\":\"hresult\",\"stage\":\"%s\",\"hex\":\"0x%08lx\",\"signed\":%ld}\n",stage,(unsigned long)hr,(long)hr);
    std::fflush(stdout);
}
static void values(const char* key,const std::vector<int>& values) {
    std::printf("\"%s\":[",key);for(size_t i=0;i<values.size();i++)std::printf("%s%d",i?",":"",values[i]);std::printf("]");
}
static HRESULT createSurface(IDirectDraw* draw, IDirectDrawSurface3** output) {
    DDSURFACEDESC desc={};desc.dwSize=sizeof(desc);desc.dwFlags=DDSD_CAPS|DDSD_WIDTH|DDSD_HEIGHT|DDSD_PIXELFORMAT;
    desc.dwWidth=640;desc.dwHeight=480;desc.ddsCaps.dwCaps=DDSCAPS_OFFSCREENPLAIN|DDSCAPS_SYSTEMMEMORY;
    desc.ddpfPixelFormat.dwSize=sizeof(DDPIXELFORMAT);desc.ddpfPixelFormat.dwFlags=DDPF_RGB|DDPF_PALETTEINDEXED8;desc.ddpfPixelFormat.dwRGBBitCount=8;
    IDirectDrawSurface* surface=nullptr;HRESULT hr=draw->CreateSurface(&desc,&surface,nullptr);result("CreateSurface.explicit8bit",hr);
    if(FAILED(hr))return hr;
    hr=surface->QueryInterface(IID_IDirectDrawSurface3,reinterpret_cast<void**>(output));surface->Release();result("QueryInterface.Surface3",hr);return hr;
}
static HRESULT writePattern(IDirectDrawSurface3* surface,int pattern) {
    DDSURFACEDESC desc={};desc.dwSize=sizeof(desc);HRESULT hr=surface->Lock(nullptr,&desc,DDLOCK_WAIT|DDLOCK_WRITEONLY,nullptr);result("Lock.source",hr);if(FAILED(hr))return hr;
    for(int y=0;y<480;y++)for(int x=0;x<640;x++){
        int value=pattern==0?x%256:pattern==1?x/256:pattern==2?y%256:y/256;
        static_cast<uint8_t*>(desc.lpSurface)[y*desc.lPitch+x]=static_cast<uint8_t>(value);
    }
    hr=surface->Unlock(desc.lpSurface);result("Unlock.source",hr);return hr;
}
static HRESULT clearSurface(IDirectDrawSurface3* surface) {
    DDSURFACEDESC desc={};desc.dwSize=sizeof(desc);HRESULT hr=surface->Lock(nullptr,&desc,DDLOCK_WAIT|DDLOCK_WRITEONLY,nullptr);result("Lock.clearDestination",hr);if(FAILED(hr))return hr;
    for(int y=0;y<480;y++)for(int x=0;x<640;x++)static_cast<uint8_t*>(desc.lpSurface)[y*desc.lPitch+x]=0;
    hr=surface->Unlock(desc.lpSurface);result("Unlock.clearDestination",hr);return hr;
}
static HRESULT readSurface(IDirectDrawSurface3* surface,std::vector<uint8_t>& output) {
    DDSURFACEDESC desc={};desc.dwSize=sizeof(desc);HRESULT hr=surface->Lock(nullptr,&desc,DDLOCK_WAIT|DDLOCK_READONLY,nullptr);result("Lock.readDestination",hr);if(FAILED(hr))return hr;
    output.resize(640*480);for(int y=0;y<480;y++)for(int x=0;x<640;x++)output[y*640+x]=static_cast<uint8_t*>(desc.lpSurface)[y*desc.lPitch+x];
    hr=surface->Unlock(desc.lpSurface);result("Unlock.readDestination",hr);return hr;
}
int main(){
    std::printf("{\"type\":\"method\",\"method\":\"DirectDrawCreate + SetCooperativeLevel(NULL,DDSCL_NORMAL); explicit8bit SYSTEMMEMORY|OFFSCREENPLAIN surfaces; no HWND, display mode change, primary surface, exclusive mode, palette, or original game process\",\"pointerBits\":%zu}\n",sizeof(void*)*8);
    IDirectDraw* draw=nullptr;HRESULT hr=DirectDrawCreate(nullptr,&draw,nullptr);result("DirectDrawCreate",hr);if(FAILED(hr))return 1;
    hr=draw->SetCooperativeLevel(nullptr,DDSCL_NORMAL);result("SetCooperativeLevel.NULL.NORMAL",hr);if(FAILED(hr)){draw->Release();return 2;}
    IDirectDrawSurface3 *source=nullptr,*destination=nullptr;
    hr=createSurface(draw,&source);if(SUCCEEDED(hr))hr=createSurface(draw,&destination);
    if(FAILED(hr)){if(source)source->Release();draw->Release();return 3;}
    const int sizes[][4]={{213,160,0,0},{213,160,426,320},{160,120,0,0},{160,120,480,360},{128,96,0,0},{128,96,512,384},{160,96,0,0},{160,96,480,384}};
    for(const auto& size:sizes){
        const int width=size[0],height=size[1],left=size[2],top=size[3];std::vector<uint8_t> rounds[4];
        for(int round=0;round<4;round++){
            std::printf("{\"type\":\"round\",\"width\":%d,\"height\":%d,\"left\":%d,\"top\":%d,\"round\":%d}\n",width,height,left,top,round);
            hr=writePattern(source,round);if(FAILED(hr))break;hr=clearSurface(destination);if(FAILED(hr))break;
            RECT from={0,0,640,480},to={left,top,left+width,top+height};hr=destination->Blt(&to,source,&from,DDBLT_WAIT,nullptr);result("Blt.WAIT",hr);if(FAILED(hr))break;
            hr=readSurface(destination,rounds[round]);if(FAILED(hr))break;
        }
        if(FAILED(hr))break;
        std::vector<int> xs(width),ys(height);for(int x=0;x<width;x++)xs[x]=rounds[0][top*640+left+x]+256*rounds[1][top*640+left+x];for(int y=0;y<height;y++)ys[y]=rounds[2][(top+y)*640+left]+256*rounds[3][(top+y)*640+left];
        int separabilityErrors=0,outsideNonzero=0;
        for(int y=0;y<480;y++)for(int x=0;x<640;x++){
            if(x>=left&&x<left+width&&y>=top&&y<top+height){if(rounds[0][y*640+x]+256*rounds[1][y*640+x]!=xs[x-left]||rounds[2][y*640+x]+256*rounds[3][y*640+x]!=ys[y-top])separabilityErrors++;}
            else for(int r=0;r<4;r++)if(rounds[r][y*640+x]!=0)outsideNonzero++;
        }
        std::printf("{\"type\":\"sampling\",\"source\":[640,480],\"destination\":[%d,%d],\"destinationOrigin\":[%d,%d],\"separabilityErrors\":%d,\"outsideNonzero\":%d,",width,height,left,top,separabilityErrors,outsideNonzero);values("sourceX",xs);std::printf(",");values("sourceY",ys);std::printf("}\n");std::fflush(stdout);
    }
    destination->Release();source->Release();draw->Release();return FAILED(hr)?4:0;
}
