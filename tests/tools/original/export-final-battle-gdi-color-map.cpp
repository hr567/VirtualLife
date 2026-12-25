// Temporary Audit39 evidence probe. Original executable code is never loaded or called.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <ddraw.h>
#include <cstdio>
#include <cstdint>
#include <cstddef>
#include <cstring>
#include <string>
#include <vector>
#include <array>

template <typename T> struct Com {
    T* p = nullptr;
    ~Com() { if (p) p->Release(); }
};
static constexpr int WIDTH = 640, HEIGHT = 480;
static void hr(const char* stage, HRESULT value) {
    std::printf("{\"type\":\"api\",\"stage\":\"%s\",\"hresult\":\"%08lx\",\"succeeded\":%s}\n",
        stage, static_cast<unsigned long>(value), SUCCEEDED(value) ? "true" : "false");
}
static void hex(const void* data, size_t count) {
    const auto* bytes = static_cast<const unsigned char*>(data);
    std::printf("\"");
    for (size_t i = 0; i < count; ++i) std::printf("%02x", bytes[i]);
    std::printf("\"");
}
static bool load_palette(const wchar_t* path, std::array<PALETTEENTRY, 256>& entries) {
    FILE* f = nullptr;
    if (_wfopen_s(&f, path, L"rb") != 0 || !f) return false;
    unsigned char bytes[1025] = {};
    const size_t count = std::fread(bytes, 1, sizeof(bytes), f);
    const bool io_ok = std::ferror(f) == 0;
    std::fclose(f);
    if (!io_ok || count != 1024) return false;
    for (int i = 0; i < 256; ++i) {
        if (bytes[4 * i + 3] != 255) return false;
        entries[i] = { bytes[4 * i], bytes[4 * i + 1], bytes[4 * i + 2], 0 };
    }
    return true;
}
static HRESULT clear_index(IDirectDrawSurface3* surface, uint8_t value) {
    DDSURFACEDESC desc = {}; desc.dwSize = sizeof(desc);
    HRESULT result = surface->Lock(nullptr, &desc, DDLOCK_WAIT | DDLOCK_WRITEONLY, nullptr);
    if (FAILED(result)) return result;
    for (int y = 0; y < HEIGHT; ++y)
        std::memset(static_cast<uint8_t*>(desc.lpSurface) + ptrdiff_t(y) * desc.lPitch, value, WIDTH);
    return surface->Unlock(desc.lpSurface);
}
static HRESULT read_indices(IDirectDrawSurface3* surface, std::vector<uint8_t>& result) {
    DDSURFACEDESC desc = {}; desc.dwSize = sizeof(desc);
    HRESULT value = surface->Lock(nullptr, &desc, DDLOCK_WAIT | DDLOCK_READONLY, nullptr);
    if (FAILED(value)) return value;
    result.resize(WIDTH * HEIGHT);
    for (int y = 0; y < HEIGHT; ++y)
        std::memcpy(result.data() + y * WIDTH,
            static_cast<uint8_t*>(desc.lpSurface) + ptrdiff_t(y) * desc.lPitch, WIDTH);
    return surface->Unlock(desc.lpSurface);
}
static bool save_new(const std::wstring& path, const std::vector<uint8_t>& data) {
    HANDLE file = CreateFileW(path.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE) return false;
    DWORD written = 0;
    const BOOL ok = WriteFile(file, data.data(), static_cast<DWORD>(data.size()), &written, nullptr);
    const BOOL closed = CloseHandle(file);
    return ok && closed && written == data.size();
}
static void histogram(const std::array<size_t, 256>& counts, const std::array<PALETTEENTRY, 256>& palette) {
    bool first = true;
    std::printf("[");
    for (int i = 0; i < 256; ++i) if (counts[i]) {
        if (!first) std::printf(",");
        const auto& e = palette[i];
        std::printf("{\"index\":%d,\"count\":%zu,\"paletteRgb\":[%u,%u,%u]}", i, counts[i], e.peRed, e.peGreen, e.peBlue);
        first = false;
    }
    std::printf("]");
}
static void font_metadata(HDC dc, const char* name) {
    LOGFONTA font = {};
    HGDIOBJ object = GetCurrentObject(dc, OBJ_FONT);
    const int object_bytes = object ? GetObjectA(object, sizeof(font), &font) : 0;
    char face[256] = {};
    const int face_count = GetTextFaceA(dc, static_cast<int>(sizeof(face)), face);
    TEXTMETRICA metrics = {};
    const BOOL metrics_ok = GetTextMetricsA(dc, &metrics);
    std::printf("{\"type\":\"fontMetadata\",\"case\":\"%s\",\"getObjectBytes\":%d,\"getTextFaceCount\":%d,\"textFaceBytesHex\":",
        name, object_bytes, face_count);
    hex(face, std::strlen(face));
    std::printf(",\"logFontFaceBytesHex\":");
    hex(font.lfFaceName, strnlen_s(font.lfFaceName, LF_FACESIZE));
    std::printf(",\"logFont\":{\"height\":%ld,\"width\":%ld,\"weight\":%ld,\"charSet\":%u,\"outPrecision\":%u,\"clipPrecision\":%u,\"quality\":%u,\"pitchAndFamily\":%u},"
        "\"textMetricsOk\":%s,\"textMetrics\":{\"height\":%ld,\"ascent\":%ld,\"descent\":%ld,\"averageWidth\":%ld,\"maxWidth\":%ld,\"weight\":%ld},"
        "\"device\":{\"bitsPixel\":%d,\"planes\":%d,\"numColors\":%d,\"rasterCaps\":%d,\"logPixelsX\":%d,\"logPixelsY\":%d}}\n",
        font.lfHeight, font.lfWidth, font.lfWeight, font.lfCharSet, font.lfOutPrecision, font.lfClipPrecision, font.lfQuality, font.lfPitchAndFamily,
        metrics_ok ? "true" : "false", metrics.tmHeight, metrics.tmAscent, metrics.tmDescent, metrics.tmAveCharWidth, metrics.tmMaxCharWidth, metrics.tmWeight,
        GetDeviceCaps(dc, BITSPIXEL), GetDeviceCaps(dc, PLANES), GetDeviceCaps(dc, NUMCOLORS), GetDeviceCaps(dc, RASTERCAPS),
        GetDeviceCaps(dc, LOGPIXELSX), GetDeviceCaps(dc, LOGPIXELSY));
}
static bool draw_case(IDirectDrawSurface3* surface, const std::array<PALETTEENTRY, 256>& palette,
        const std::wstring& directory, const char* font_name, int requested_height,
        const char* color_name, COLORREF color, uint8_t background) {
    char name[128] = {};
    std::snprintf(name, sizeof(name), "%s-%s-bg%03u", font_name, color_name, background);
    HRESULT value = clear_index(surface, background); hr("Lock/write/Unlock", value);
    if (FAILED(value)) return false;
    HDC dc = nullptr;
    value = surface->GetDC(&dc); hr("GetDC", value);
    if (FAILED(value) || !dc) return false;
    HFONT requested_font = nullptr;
    HGDIOBJ previous_font = nullptr;
    bool drawing_ok = true;
    if (requested_height) {
        // Exact original CreateFontA request bytes, not a historical font-output claim.
        const char face[] = { static_cast<char>(0xcb), static_cast<char>(0xce),
            static_cast<char>(0xcc), static_cast<char>(0xe5), 0 };
        requested_font = CreateFontA(requested_height, 0, 0, 0, 400, FALSE, FALSE, FALSE,
            0x86, 0, 0, 0, 0, face);
        if (requested_font) previous_font = SelectObject(dc, requested_font);
        drawing_ok = requested_font && previous_font && previous_font != HGDI_ERROR;
        std::printf("{\"type\":\"fontRequest\",\"case\":\"%s\",\"faceBytesHex\":\"cbcecce5\",\"height\":%d,\"width\":0,\"weight\":400,"
            "\"charSet\":134,\"outPrecision\":0,\"clipPrecision\":0,\"quality\":0,\"pitchAndFamily\":0,\"createdAndSelected\":%s}\n",
            name, requested_height, drawing_ok ? "true" : "false");
    }
    font_metadata(dc, name);
    const int previous_background = SetBkMode(dc, TRANSPARENT);
    const COLORREF previous_color = SetTextColor(dc, color);
    const char text[] = "0123456789";
    SIZE extent = {};
    const BOOL extent_ok = GetTextExtentPoint32A(dc, text, 10, &extent);
    const BOOL text_ok = drawing_ok && TextOutA(dc, 10, 10, text, 10);
    const COLORREF pixel_return = SetPixel(dc, 2, 2, color);
    const COLORREF pixel_read = GetPixel(dc, 2, 2);
    const BOOL flushed = GdiFlush();
    std::printf("{\"type\":\"drawing\",\"case\":\"%s\",\"text\":\"0123456789\",\"textPosition\":[10,10],\"textLength\":10,"
        "\"colorref\":\"%08lx\",\"previousBkMode\":%d,\"previousTextColorref\":\"%08lx\",\"textExtentOk\":%s,"
        "\"textExtent\":[%ld,%ld],\"textOutSucceeded\":%s,\"setPixelPosition\":[2,2],\"setPixelReturnColorref\":\"%08lx\","
        "\"getPixelColorref\":\"%08lx\",\"gdiFlushSucceeded\":%s}\n", name, static_cast<unsigned long>(color),
        previous_background, static_cast<unsigned long>(previous_color), extent_ok ? "true" : "false", extent.cx, extent.cy,
        text_ok ? "true" : "false", static_cast<unsigned long>(pixel_return), static_cast<unsigned long>(pixel_read), flushed ? "true" : "false");
    drawing_ok = drawing_ok && previous_background != 0 && previous_color != CLR_INVALID && extent_ok && text_ok
        && pixel_return != CLR_INVALID && pixel_read != CLR_INVALID && flushed;
    if (previous_font && previous_font != HGDI_ERROR) {
        HGDIOBJ restored = SelectObject(dc, previous_font);
        drawing_ok = drawing_ok && restored && restored != HGDI_ERROR;
    }
    if (requested_font) drawing_ok = DeleteObject(requested_font) && drawing_ok;
    value = surface->ReleaseDC(dc); hr("ReleaseDC", value);
    if (FAILED(value)) return false;
    std::vector<uint8_t> pixels;
    value = read_indices(surface, pixels); hr("Lock/read/Unlock", value);
    if (FAILED(value)) return false;
    std::string file_name = std::string(name) + ".indices.bin";
    std::wstring file_name_w(file_name.begin(), file_name.end());
    const bool saved = save_new(directory + L"\\" + file_name_w, pixels);
    std::array<size_t, 256> all = {}, changed_text = {};
    size_t changed = 0;
    int left = WIDTH, top = HEIGHT, right = -1, bottom = -1;
    for (int y = 0; y < HEIGHT; ++y) for (int x = 0; x < WIDTH; ++x) {
        const uint8_t index = pixels[y * WIDTH + x]; ++all[index];
        if (index != background && !(x == 2 && y == 2)) {
            ++changed_text[index]; ++changed;
            if (x < left) left = x; if (x > right) right = x;
            if (y < top) top = y; if (y > bottom) bottom = y;
        }
    }
    const uint8_t set_pixel_index = pixels[2 * WIDTH + 2];
    std::printf("{\"type\":\"observation\",\"case\":\"%s\",\"requestedFont\":\"%s\",\"requestedHeight\":%d,\"backgroundIndex\":%u,"
        "\"colorName\":\"%s\",\"colorref\":\"%08lx\",\"setPixelIndex\":%u,\"setPixelPaletteRgb\":[%u,%u,%u],"
        "\"textChangedPixelCount\":%zu,\"textChangedBoundsInclusive\":[%d,%d,%d,%d],\"changedTextIndexHistogram\":",
        name, font_name, requested_height, background, color_name, static_cast<unsigned long>(color),
        set_pixel_index, palette[set_pixel_index].peRed, palette[set_pixel_index].peGreen, palette[set_pixel_index].peBlue,
        changed, left, top, right, bottom);
    histogram(changed_text, palette);
    std::printf(",\"allIndexHistogram\":"); histogram(all, palette);
    std::printf(",\"indicesFile\":\"%s\",\"indicesBytes\":%zu,\"saved\":%s,\"apiSucceeded\":%s}\n",
        file_name.c_str(), pixels.size(), saved ? "true" : "false", drawing_ok ? "true" : "false");
    std::fflush(stdout);
    return saved && drawing_ok;
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 3) {
        std::fprintf(stderr, "Usage: modern-offscreen-gdi.exe <palette.rgba.bin> <new-output-directory>\n");
        return 64;
    }
    std::printf("{\"type\":\"method\",\"pointerBits\":%zu,\"ansiCodePage\":%u,\"oemCodePage\":%u,\"width\":640,\"height\":480,"
        "\"surfaceInterface\":\"IDirectDrawSurface3\",\"paletteFlags\":\"00000044\","
        "\"description\":\"Modern Windows DirectDrawCreate; NULL/DDSCL_NORMAL; explicit 8-bit system-memory offscreen surface. "
        "No HWND, primary surface, display change, original game, injected DLL, browser or GUI. Exact input palette, "
        "transparent TextOutA and SetPixel then ReleaseDC/Lock index readback. Modern-host observations only; "
        "no original Win9x color or glyph fidelity is claimed. Changed-text histograms exclude pixels unchanged from the stated baseline; "
        "two baseline indices and complete raw index buffers retain that limitation.\"}\n", sizeof(void*) * 8, GetACP(), GetOEMCP());
    std::array<PALETTEENTRY, 256> entries = {};
    if (!load_palette(argv[1], entries)) {
        std::printf("{\"type\":\"failure\",\"stage\":\"inputPalette\",\"message\":\"Expected exactly 1024 RGBA bytes with alpha255.\"}\n");
        return 65;
    }
    Com<IDirectDraw> draw;
    HRESULT value = DirectDrawCreate(nullptr, &draw.p, nullptr); hr("DirectDrawCreate", value);
    if (FAILED(value)) return 1;
    value = draw.p->SetCooperativeLevel(nullptr, DDSCL_NORMAL); hr("SetCooperativeLevel(NULL,DDSCL_NORMAL)", value);
    if (FAILED(value)) return 2;
    DDSURFACEDESC desc = {}; desc.dwSize = sizeof(desc);
    desc.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    desc.dwWidth = WIDTH; desc.dwHeight = HEIGHT;
    desc.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    desc.ddpfPixelFormat.dwSize = sizeof(DDPIXELFORMAT);
    desc.ddpfPixelFormat.dwFlags = DDPF_RGB | DDPF_PALETTEINDEXED8;
    desc.ddpfPixelFormat.dwRGBBitCount = 8;
    Com<IDirectDrawSurface> initial;
    value = draw.p->CreateSurface(&desc, &initial.p, nullptr); hr("CreateSurface", value);
    if (FAILED(value)) return 3;
    Com<IDirectDrawSurface3> surface;
    value = initial.p->QueryInterface(IID_IDirectDrawSurface3, reinterpret_cast<void**>(&surface.p)); hr("QueryInterface(IDirectDrawSurface3)", value);
    if (FAILED(value)) return 4;
    Com<IDirectDrawPalette> palette;
    value = draw.p->CreatePalette(DDPCAPS_8BIT | DDPCAPS_ALLOW256, entries.data(), &palette.p, nullptr); hr("CreatePalette(0x44)", value);
    if (FAILED(value)) return 5;
    value = surface.p->SetPalette(palette.p); hr("SetPalette", value);
    if (FAILED(value)) return 6;
    std::array<PALETTEENTRY, 256> installed = {};
    value = palette.p->GetEntries(0, 0, 256, installed.data()); hr("GetEntries", value);
    if (FAILED(value)) return 7;
    int mismatches = 0;
    for (int i = 0; i < 256; ++i) {
        mismatches += installed[i].peRed != entries[i].peRed || installed[i].peGreen != entries[i].peGreen
            || installed[i].peBlue != entries[i].peBlue || installed[i].peFlags != entries[i].peFlags;
    }
    std::printf("{\"type\":\"installedPalette\",\"entryMismatches\":%d}\n", mismatches);
    if (mismatches) return 8;
    DDSURFACEDESC actual = {}; actual.dwSize = sizeof(actual);
    value = surface.p->GetSurfaceDesc(&actual); hr("GetSurfaceDesc", value);
    if (FAILED(value)) return 9;
    std::printf("{\"type\":\"surface\",\"width\":%lu,\"height\":%lu,\"pitch\":%ld,\"caps\":\"%08lx\",\"pixelFlags\":\"%08lx\",\"bitsPerPixel\":%lu}\n",
        actual.dwWidth, actual.dwHeight, actual.lPitch, actual.ddsCaps.dwCaps, actual.ddpfPixelFormat.dwFlags, actual.ddpfPixelFormat.dwRGBBitCount);
    if (actual.dwWidth != WIDTH || actual.dwHeight != HEIGHT || actual.ddpfPixelFormat.dwRGBBitCount != 8 ||
        !(actual.ddpfPixelFormat.dwFlags & DDPF_PALETTEINDEXED8)) return 10;
    struct Font { const char* name; int height; };
    const Font fonts[] = { {"inherited-dc", 0}, {"original-request-ansi16", 16}, {"original-request-ansi12", 12} };
    struct Color { const char* name; COLORREF value; };
    const Color colors[] = { {"red", RGB(255,0,0)}, {"white", RGB(255,255,255)} };
    const uint8_t backgrounds[] = { 0, 127 };
    int attempted = 0, completed = 0;
    for (const auto& font : fonts) for (const auto& color : colors) for (uint8_t background : backgrounds) {
        ++attempted;
        const bool ok = draw_case(surface.p, entries, argv[2], font.name, font.height, color.name, color.value, background);
        if (ok) ++completed;
        else {
            std::printf("{\"type\":\"result\",\"completed\":false,\"attemptedCases\":%d,\"completedCases\":%d,\"plannedCases\":12}\n", attempted, completed);
            return 11;
        }
    }
    std::printf("{\"type\":\"result\",\"completed\":true,\"attemptedCases\":%d,\"completedCases\":%d,\"plannedCases\":12}\n", attempted, completed);
    return 0;
}
