// Narrow ABI bridge compiled against the installed Microsoft header.
// SDK sources remain external; optional private runtime packages preserve Microsoft notices.
#include <windows.h>
#pragma warning(push)
#pragma warning(disable: 4245) // SDK 0.24.5 intentionally assigns -1 to DWORD constants.
#include <SimConnect.h>
#pragma warning(pop)
#include <cstdint>
#include <cstring>
#include <new>
#include <cstdio>

struct RfiEvent {
    uint32_t kind, request, code, detail;
    double values[16]; // Six-pack definition; explicit SDK units, copied before next dispatch.
};
static_assert(sizeof(RfiEvent) == 144, "Rust/C event layout changed");
static_assert(sizeof(SIMCONNECT_RECV_SIMOBJECT_DATA) == 44, "Unexpected SDK packet layout");
struct Client {
    DWORD definition = 2, count = 16;
    HMODULE dll = nullptr;
    HANDLE connection = nullptr;
    decltype(&SimConnect_Open) open = nullptr;
    decltype(&SimConnect_Close) close = nullptr;
    decltype(&SimConnect_AddToDataDefinition) define = nullptr;
    decltype(&SimConnect_SubscribeToSystemEvent) subscribe = nullptr;
    decltype(&SimConnect_RequestDataOnSimObject) request = nullptr;
    decltype(&SimConnect_RequestSystemState) state = nullptr;
    decltype(&SimConnect_GetNextDispatch) next = nullptr;
    decltype(&SimConnect_MapClientEventToSimEvent) map_event = nullptr;
    decltype(&SimConnect_TransmitClientEvent_EX1) transmit = nullptr;
    ~Client() {
        if (connection && close) close(connection);
        if (dll) FreeLibrary(dll);
    }
};
// GetProcAddress returns an untyped function address; memcpy avoids C4191 while
// preserving the exact calling convention/types from the SDK declaration.
template<typename T> bool load(HMODULE dll, const char* name, T& out) {
    auto address = GetProcAddress(dll, name);
    static_assert(sizeof(address) == sizeof(out), "Function pointer size");
    std::memcpy(&out, &address, sizeof(out));
    return address != nullptr;
}
extern "C" void* rfi_sc_open(const wchar_t* path, uint32_t* stage, uint32_t* error) {
    *stage = 1; *error = ERROR_NOT_ENOUGH_MEMORY;
    auto c = new (std::nothrow) Client();
    if (!c) return nullptr;
    c->dll = LoadLibraryExW(path, nullptr, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!c->dll) { *error = GetLastError(); delete c; return nullptr; }
    *stage = 2; *error = ERROR_PROC_NOT_FOUND;
    if (!(load(c->dll,"SimConnect_Open",c->open) && load(c->dll,"SimConnect_Close",c->close)
        && load(c->dll,"SimConnect_AddToDataDefinition",c->define)
        && load(c->dll,"SimConnect_SubscribeToSystemEvent",c->subscribe)
        && load(c->dll,"SimConnect_RequestDataOnSimObject",c->request)
        && load(c->dll,"SimConnect_RequestSystemState",c->state)
        && load(c->dll,"SimConnect_GetNextDispatch",c->next))) { delete c; return nullptr; }
    *stage = 3;
    auto hr = c->open(&c->connection, "Round Flight Instruments", nullptr, 0, nullptr, SIMCONNECT_OPEN_CONFIGINDEX_LOCAL);
    if (FAILED(hr)) { *error = static_cast<uint32_t>(hr); delete c; return nullptr; }
    *stage = 4;
    const char* names[] = {"INDICATED ALTITUDE", "PRESSURE ALTITUDE", "KOHLSMAN SETTING HG:1", "PARTIAL PANEL ALTIMETER",
        "ATTITUDE INDICATOR PITCH DEGREES", "ATTITUDE INDICATOR BANK DEGREES", "PARTIAL PANEL ATTITUDE",
        "AIRSPEED INDICATED", "PARTIAL PANEL AIRSPEED", "PLANE HEADING DEGREES MAGNETIC", "PARTIAL PANEL HEADING",
        "VERTICAL SPEED", "PARTIAL PANEL VERTICAL VELOCITY", "TURN INDICATOR RATE", "TURN COORDINATOR BALL", "PARTIAL PANEL TURN COORDINATOR"};
    const char* units[] = {"feet", "feet", "inHg", "enum", "degrees", "degrees", "enum",
        "knots", "enum", "degrees", "enum", "feet per minute", "enum", "degrees per second", "position 128", "enum"};
    for (unsigned i = 0; i < 16; ++i) {
        hr = c->define(c->connection, 2, names[i], units[i], SIMCONNECT_DATATYPE_FLOAT64, 0, SIMCONNECT_UNUSED);
        if (FAILED(hr)) { *error = static_cast<uint32_t>(hr); delete c; return nullptr; }
    }
    hr=c->define(c->connection, 0x7fff0001, "TITLE", nullptr, SIMCONNECT_DATATYPE_STRING128, 0, SIMCONNECT_UNUSED);
    if (FAILED(hr)) { *error=static_cast<uint32_t>(hr);delete c;return nullptr; }
    const char* events[] = {"Sim", "Pause_EX1", "AircraftLoaded", "FlightLoaded", "Crashed", "PositionChanged", "CrashReset"};
    for (unsigned i = 0; i < 7; ++i) {
        hr = c->subscribe(c->connection, i + 1, events[i]);
        if (FAILED(hr)) { *error = static_cast<uint32_t>(hr); delete c; return nullptr; }
    }
    *stage = 0; *error = 0; return c;
}
struct RfiDefinition { const char* name; const char* unit; };
extern "C" int32_t rfi_sc_configure(void* client, const RfiDefinition* variables, uint32_t count) {
    auto c=static_cast<Client*>(client);
    if (!variables || count==0 || count>16 || c->definition>=64) return E_INVALIDARG;
    const DWORD definition=c->definition+1;
    for (uint32_t i=0;i<count;++i) {
        if (!variables[i].name || !variables[i].unit) return E_INVALIDARG;
        auto hr=c->define(c->connection,definition,variables[i].name,variables[i].unit,SIMCONNECT_DATATYPE_FLOAT64,0,SIMCONNECT_UNUSED);
        if (FAILED(hr)) return hr;
    }
    c->definition=definition;c->count=count;return S_OK;
}
extern "C" void rfi_sc_close(void* client) { delete static_cast<Client*>(client); }
extern "C" uint64_t rfi_sc_uptime_ms() { return GetTickCount64(); }
extern "C" int32_t rfi_sc_set_baro(void* client, uint32_t pressure16, uint64_t expires_ms) {
    auto c = static_cast<Client*>(client);
    if (GetTickCount64() >= expires_ms) return E_ABORT;
    // Narrow optional write path; read-only connections never load/map it.
    if (!c->transmit) {
        if (!load(c->dll,"SimConnect_MapClientEventToSimEvent",c->map_event)
            || !load(c->dll,"SimConnect_TransmitClientEvent_EX1",c->transmit)) return E_NOINTERFACE;
        auto hr = c->map_event(c->connection, 100, "KOHLSMAN_SET");
        if (FAILED(hr)) { c->transmit = nullptr; return hr; }
    }
    if (pressure16 < 15225 || pressure16 > 16797) return E_INVALIDARG;
    if (GetTickCount64() >= expires_ms) return E_ABORT;
    return c->transmit(c->connection, SIMCONNECT_OBJECT_ID_USER, 100,
        SIMCONNECT_GROUP_PRIORITY_HIGHEST, SIMCONNECT_EVENT_FLAG_GROUPID_IS_PRIORITY,
        pressure16, 1, 0, 0, 0); // Value in hPa*16, explicitly primary altimeter index 1.
}
extern "C" int32_t rfi_sc_request(void* client, uint32_t id, uint32_t heartbeat) {
    auto c = static_cast<Client*>(client);
    if (heartbeat) return c->state(c->connection,id,"Sim");
    auto hr=c->request(c->connection,id,0x7fff0001,SIMCONNECT_OBJECT_ID_USER,SIMCONNECT_PERIOD_ONCE,0,0,0,0);
    if (FAILED(hr)) return hr;
    return c->request(c->connection,id,c->definition,SIMCONNECT_OBJECT_ID_USER,SIMCONNECT_PERIOD_ONCE,0,0,0,0);
}
// 0=empty, 1=event copied, negative=invalid packet/API failure. Pointer lifetime
// belongs to the SDK; copy all used fields before the next dispatch call.
static int32_t decode(SIMCONNECT_RECV* p, DWORD bytes, RfiEvent* out, DWORD definition = 1, DWORD expected_count = 0) {
    if (!p || bytes < sizeof(SIMCONNECT_RECV) || p->dwSize > bytes || p->dwSize < sizeof(SIMCONNECT_RECV)) return E_UNEXPECTED;
    *out = {};
    switch (p->dwID) {
    case SIMCONNECT_RECV_ID_OPEN: {
        if (p->dwSize < sizeof(SIMCONNECT_RECV_OPEN)) return E_UNEXPECTED;
        auto e = static_cast<SIMCONNECT_RECV_OPEN*>(p);
        out->kind = 1;
        const DWORD versions[] = {e->dwApplicationVersionMajor,e->dwApplicationVersionMinor,
            e->dwApplicationBuildMajor,e->dwApplicationBuildMinor,e->dwSimConnectVersionMajor,
            e->dwSimConnectVersionMinor,e->dwSimConnectBuildMajor,e->dwSimConnectBuildMinor};
        for (unsigned i=0;i<8;++i) out->values[i] = versions[i];
        break;
    }
    case SIMCONNECT_RECV_ID_QUIT: out->kind = 3; break;
    case SIMCONNECT_RECV_ID_EXCEPTION: {
        if (p->dwSize < sizeof(SIMCONNECT_RECV_EXCEPTION)) return E_UNEXPECTED;
        auto e = static_cast<SIMCONNECT_RECV_EXCEPTION*>(p);
        out->kind = 2; out->code = e->dwException; out->request = e->dwSendID; out->detail = e->dwIndex; break;
    }
    case SIMCONNECT_RECV_ID_EVENT:
    case SIMCONNECT_RECV_ID_EVENT_FILENAME: {
        if (p->dwSize < sizeof(SIMCONNECT_RECV_EVENT)) return E_UNEXPECTED;
        auto e = static_cast<SIMCONNECT_RECV_EVENT*>(p);
        out->kind = 4; out->code = e->uEventID; out->detail = e->dwData; break;
    }
    case SIMCONNECT_RECV_ID_SYSTEM_STATE: {
        if (p->dwSize < sizeof(SIMCONNECT_RECV_SYSTEM_STATE)) return E_UNEXPECTED;
        auto s = static_cast<SIMCONNECT_RECV_SYSTEM_STATE*>(p);
        out->kind = 6; out->request = s->dwRequestID; out->code = s->dwInteger; break;
    }
    case SIMCONNECT_RECV_ID_SIMOBJECT_DATA: {
        const size_t offset = sizeof(SIMCONNECT_RECV_SIMOBJECT_DATA) - sizeof(DWORD);
        if (p->dwSize < offset) return E_UNEXPECTED;
        auto header=static_cast<SIMCONNECT_RECV_SIMOBJECT_DATA*>(p);
        if (header->dwDefineID==0x7fff0001) {
            if (p->dwSize<offset+128 || header->dwDefineCount!=1 || header->dwFlags!=0
                || header->dwentrynumber!=1 || header->dwoutof!=1) return E_UNEXPECTED;
            const char* text=reinterpret_cast<const char*>(p)+offset;
            const char* end=static_cast<const char*>(std::memchr(text,0,128));
            if (!end) return E_UNEXPECTED;
            if (end==text) break; // No loaded aircraft yet; metadata is unavailable.
            out->kind=7;out->request=header->dwRequestID;out->code=header->dwObjectID;
            out->detail=static_cast<uint32_t>(end-text);std::memcpy(out->values,text,out->detail);break;
        }
        const size_t count = expected_count ? expected_count : (definition == 2 ? 16 : 4);
        if (p->dwSize < offset + count * sizeof(double)) return E_UNEXPECTED;
        auto s = static_cast<SIMCONNECT_RECV_SIMOBJECT_DATA*>(p);
        if (s->dwDefineID != definition || s->dwDefineCount != count || s->dwFlags != 0
            || s->dwentrynumber != 1 || s->dwoutof != 1) return E_UNEXPECTED;
        // USER is a request selector, not the resolved object ID in a reply.
        // Rust binds this ID only after matching a live USER request and its age.
        out->kind = 5; out->request = s->dwRequestID; out->code = s->dwObjectID;
        std::memcpy(out->values, reinterpret_cast<const char*>(p) + offset, count * sizeof(double)); break;
    }
    default: break;
    }
    return 1;
}
// Offline fixture seam: preserve captured bytes and select their definition ID.
extern "C" int32_t rfi_sc_decode_fixture(const unsigned char* input, uint32_t size, uint32_t definition, RfiEvent* out) {
    alignas(8) unsigned char copy[512] = {};
    if (!input || size > sizeof(copy)) return E_UNEXPECTED;
    std::memcpy(copy, input, size);
    return decode(reinterpret_cast<SIMCONNECT_RECV*>(copy), size, out, definition);
}
// Bounded metadata from the actual running server, not the SDK/DLL filename.
static void report_server(const SIMCONNECT_RECV_OPEN& e) {
    char name[256 * 6 + 1] = {}; size_t used = 0;
    for (unsigned i=0;i<sizeof(e.szApplicationName) && e.szApplicationName[i];++i) {
        unsigned char ch = static_cast<unsigned char>(e.szApplicationName[i]);
        if (ch >= 32 && ch < 127 && ch != '"' && ch != '\\') name[used++] = static_cast<char>(ch);
        else { std::snprintf(name+used,7,"\\u%04X",ch); used += 6; }
    }
    name[used] = 0;
    std::fprintf(stderr,"SIMULATOR {\"name\":\"%s\",\"application_version\":[%lu,%lu,%lu,%lu],\"simconnect_version\":[%lu,%lu,%lu,%lu]}\n",
        name,e.dwApplicationVersionMajor,e.dwApplicationVersionMinor,e.dwApplicationBuildMajor,e.dwApplicationBuildMinor,
        e.dwSimConnectVersionMajor,e.dwSimConnectVersionMinor,e.dwSimConnectBuildMajor,e.dwSimConnectBuildMinor);
    std::fflush(stderr);
}
extern "C" int32_t rfi_sc_poll(void* client, RfiEvent* out) {
    auto c = static_cast<Client*>(client);
    SIMCONNECT_RECV* p = nullptr; DWORD bytes = 0;
    auto hr = c->next(c->connection, &p, &bytes);
    if (hr == E_FAIL) return 0; // SDK also uses E_FAIL when its queue is empty.
    if (FAILED(hr)) return hr;
    // A profile change cancels the preceding definition. Replies already in the
    // SDK queue belong to that cancelled request, not a malformed new snapshot.
    if (p && bytes>=sizeof(SIMCONNECT_RECV) && p->dwSize<=bytes && p->dwSize>=40
        && p->dwID==SIMCONNECT_RECV_ID_SIMOBJECT_DATA) {
        auto old=static_cast<SIMCONNECT_RECV_SIMOBJECT_DATA*>(p);
        if (old->dwDefineID>=2 && old->dwDefineID<c->definition) { *out={};return 1; }
    }
    const auto result = decode(p, bytes, out, c->definition, c->count);
    if (result < 0) {
        // One terminal diagnostic, not a per-poll trace. Read only bounded fields.
        std::fprintf(stderr, "Local SimConnect packet validation rejected: bytes=%lu", bytes);
        if (p && bytes >= sizeof(SIMCONNECT_RECV)) {
            std::fprintf(stderr, " size=%lu version=%lu id=%lu", p->dwSize, p->dwVersion, p->dwID);
            if (p->dwID == SIMCONNECT_RECV_ID_SIMOBJECT_DATA && bytes >= 40 && p->dwSize >= 40) {
                auto s = static_cast<SIMCONNECT_RECV_SIMOBJECT_DATA*>(p);
                std::fprintf(stderr, " request=%lu definition=%lu object=%lu count=%lu flags=%lu entry=%lu/%lu",
                    s->dwRequestID, s->dwDefineID, s->dwObjectID, s->dwDefineCount, s->dwFlags, s->dwentrynumber, s->dwoutof);
            }
        }
        std::fprintf(stderr, "\n");
        return 2; // Distinct from raw negative SDK HRESULTs.
    }
    if (result == 1 && out->kind == 1) report_server(*static_cast<SIMCONNECT_RECV_OPEN*>(p));
    return result;
}
// Packet fixtures exercise the actual native decoder against this SDK's layout.
// No fake SDK DLL or simulated-data mode is linked into the provider.
extern "C" uint32_t rfi_sc_decoder_test() {
    alignas(8) unsigned char bytes[72] = {};
    auto p = reinterpret_cast<SIMCONNECT_RECV_SIMOBJECT_DATA*>(bytes);
    p->dwSize = sizeof(bytes); p->dwID = SIMCONNECT_RECV_ID_SIMOBJECT_DATA;
    p->dwRequestID = 42; p->dwDefineID = 1; p->dwDefineCount = 4;
    p->dwentrynumber = 1; p->dwoutof = 1;
    const double values[] = {8500.0, 8300.0, 30.12, 0.0};
    std::memcpy(bytes + 40, values, sizeof(values));
    RfiEvent out = {};
    if (decode(p, sizeof(bytes), &out) != 1 || out.kind != 5 || out.request != 42 || std::memcmp(out.values, values, sizeof(values))) return 1;
    if (decode(p, 71, &out) >= 0) return 2;
    p->dwSize = 71;
    if (decode(p, 71, &out) >= 0) return 3;
    p->dwSize = sizeof(bytes); p->dwDefineCount = 3;
    if (decode(p, sizeof(bytes), &out) >= 0) return 4;
    p->dwDefineCount = 4; p->dwObjectID = 1;
    if (decode(p, sizeof(bytes), &out) != 1 || out.code != 1) return 5;
    if (decode(nullptr, 0, &out) >= 0) return 6;
    SIMCONNECT_RECV_EVENT event = {};
    event.dwSize = sizeof(event); event.dwID = SIMCONNECT_RECV_ID_EVENT;
    event.uEventID = 2; event.dwData = 4;
    if (decode(&event, sizeof(event), &out) != 1 || out.kind != 4 || out.code != 2 || out.detail != 4) return 7;
    event.dwSize = sizeof(event) - 1;
    if (decode(&event, sizeof(event), &out) >= 0) return 8;
    return 0;
}

extern "C" uint32_t rfi_sc_open_metadata_test() {
    SIMCONNECT_RECV_OPEN e = {}; e.dwID=SIMCONNECT_RECV_ID_OPEN; e.dwSize=sizeof(e);
    e.dwApplicationVersionMajor=1; e.dwApplicationVersionMinor=38;
    e.dwApplicationBuildMajor=2; e.dwApplicationBuildMinor=0;
    e.dwSimConnectVersionMajor=10;
    RfiEvent out = {};
    if (decode(&e,sizeof(e),&out)!=1 || out.kind!=1 || out.values[1]!=38 || out.values[4]!=10) return 1;
    for (DWORD n=0;n<sizeof(e);++n) if (decode(&e,n,&out)>=0) return 2;
    e.dwSize=sizeof(e)-1; if (decode(&e,sizeof(e),&out)>=0) return 3;
    return 0;
}

extern "C" uint32_t rfi_sc_profile_decoder_test() {
    alignas(8) unsigned char bytes[168]={};
    auto p=reinterpret_cast<SIMCONNECT_RECV_SIMOBJECT_DATA*>(bytes);
    p->dwSize=sizeof(bytes);p->dwID=SIMCONNECT_RECV_ID_SIMOBJECT_DATA;
    p->dwRequestID=23;p->dwDefineID=0x7fff0001;p->dwDefineCount=1;p->dwentrynumber=1;p->dwoutof=1;
    const char title[]="Fixture Add-on";std::memcpy(bytes+40,title,sizeof(title));
    RfiEvent out={};
    if (decode(p,sizeof(bytes),&out,3,2)!=1 || out.kind!=7 || out.request!=23
        || out.detail!=sizeof(title)-1 || std::memcmp(out.values,title,sizeof(title)-1)) return 1;
    if (decode(p,167,&out,3,2)>=0) return 2;
    std::memset(bytes+40,'x',128);if (decode(p,sizeof(bytes),&out,3,2)>=0) return 3;
    bytes[40]=0;if (decode(p,sizeof(bytes),&out,3,2)!=1 || out.kind!=0) return 6;
    p->dwDefineID=3;p->dwDefineCount=2;p->dwSize=56;
    const double values[]={350.0,29.92};std::memcpy(bytes+40,values,sizeof(values));
    if (decode(p,56,&out,3,2)!=1 || out.kind!=5 || out.values[0]!=350.0 || out.values[1]!=29.92) return 4;
    p->dwDefineCount=3;if (decode(p,56,&out,3,2)>=0) return 5;
    return 0;
}
