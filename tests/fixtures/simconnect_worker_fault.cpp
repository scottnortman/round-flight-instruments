// DEVELOPMENT TEST ONLY. Never distribute this DLL as the Microsoft runtime.
// Exercise the real shim/worker/supervisor with faults inside a loaded DLL.
#include <windows.h>
#include <SimConnect.h>
#include <cstring>
#include <deque>
#include <vector>
#include <fstream>
#include <cstdlib>
#include <map>
#include <string>
static std::map<DWORD,std::vector<std::pair<std::string,std::string>>> definitions;
static std::deque<std::vector<char>> packets;
static std::vector<char> current;
static int generation = 0, reads = 0;
static bool malformed = false;
template<class T> void enqueue(T value, DWORD id) {
    value.dwSize = sizeof(T); value.dwVersion = 1; value.dwID = id;
    const char* bytes = reinterpret_cast<const char*>(&value);
    packets.emplace_back(bytes, bytes + sizeof(T));
}
static void crash() {
    SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
    RaiseException(EXCEPTION_ACCESS_VIOLATION, EXCEPTION_NONCONTINUABLE, 0, nullptr);
    ExitProcess(99); // Unreachable unless a debugger consumes the exception.
}
#pragma comment(linker, "/EXPORT:SimConnect_Open")
#pragma comment(linker, "/EXPORT:SimConnect_Close")
#pragma comment(linker, "/EXPORT:SimConnect_AddToDataDefinition")
#pragma comment(linker, "/EXPORT:SimConnect_SubscribeToSystemEvent")
#pragma comment(linker, "/EXPORT:SimConnect_RequestSystemState")
#pragma comment(linker, "/EXPORT:SimConnect_RequestDataOnSimObject")
#pragma comment(linker, "/EXPORT:SimConnect_GetNextDispatch")
#define API SIMCONNECTAPI
API SimConnect_Open(HANDLE* handle, LPCSTR, HWND, DWORD, HANDLE, DWORD) {
    auto path = std::getenv("RFI_FIXTURE_STATE");
    if (!path) return E_INVALIDARG; // Cannot accidentally run as a normal source.
    std::ifstream(path) >> generation;
    std::ofstream(path) << ++generation;
    malformed = std::getenv("RFI_FIXTURE_MALFORMED") != nullptr;
    if (!malformed && generation == 2) crash(); // Also exercise failed reopen.
    *handle = reinterpret_cast<HANDLE>(1);
    SIMCONNECT_RECV_OPEN opened{};
    std::strcpy(opened.szApplicationName,"MSFS worker fixture");
    opened.dwApplicationVersionMajor=1; opened.dwApplicationVersionMinor=38;
    opened.dwApplicationBuildMajor=2; opened.dwSimConnectVersionMajor=10;
    enqueue(opened, SIMCONNECT_RECV_ID_OPEN);
    return S_OK;
}
API SimConnect_Close(HANDLE) { return S_OK; }
API SimConnect_AddToDataDefinition(HANDLE, SIMCONNECT_DATA_DEFINITION_ID id, const char* name, const char* unit, SIMCONNECT_DATATYPE, float, DWORD) {
    definitions[id].emplace_back(name,unit?unit:"");return S_OK;
}
API SimConnect_SubscribeToSystemEvent(HANDLE, SIMCONNECT_CLIENT_EVENT_ID id, const char*) {
    if (id <= 2) {
        SIMCONNECT_RECV_EVENT e{}; e.uEventID = id; e.dwData = id == 1 ? 1 : 0;
        enqueue(e, SIMCONNECT_RECV_ID_EVENT);
    }
    return S_OK;
}
API SimConnect_RequestSystemState(HANDLE, SIMCONNECT_DATA_REQUEST_ID id, const char*) {
    SIMCONNECT_RECV_SYSTEM_STATE s{}; s.dwRequestID = id; s.dwInteger = 1;
    enqueue(s, SIMCONNECT_RECV_ID_SYSTEM_STATE); return S_OK;
}
API SimConnect_RequestDataOnSimObject(HANDLE, SIMCONNECT_DATA_REQUEST_ID id, SIMCONNECT_DATA_DEFINITION_ID definition, SIMCONNECT_OBJECT_ID, SIMCONNECT_PERIOD, SIMCONNECT_DATA_REQUEST_FLAG, DWORD, DWORD, DWORD) {
    if (definition==0x7fff0001) {
        std::vector<char> bytes(168);auto p=reinterpret_cast<SIMCONNECT_RECV_SIMOBJECT_DATA*>(bytes.data());
        p->dwSize=168;p->dwVersion=1;p->dwID=SIMCONNECT_RECV_ID_SIMOBJECT_DATA;
        p->dwRequestID=id;p->dwObjectID=generation;p->dwDefineID=definition;p->dwDefineCount=1;p->dwentrynumber=1;p->dwoutof=1;
        const char title[]="MSFS fixture aircraft";std::memcpy(bytes.data()+40,title,sizeof(title));packets.push_back(bytes);return S_OK;
    }
    if (!malformed && generation == 1 && ++reads == 20) crash();
    const auto& variables=definitions[definition];const DWORD count=static_cast<DWORD>(variables.size());
    std::vector<char> bytes(40+count*sizeof(double));
    auto p = reinterpret_cast<SIMCONNECT_RECV_SIMOBJECT_DATA*>(bytes.data());
    p->dwSize = static_cast<DWORD>(bytes.size()); p->dwVersion = 1; p->dwID = SIMCONNECT_RECV_ID_SIMOBJECT_DATA;
    p->dwRequestID = id; p->dwObjectID = generation; p->dwDefineID = definition;
    p->dwDefineCount = malformed ? count-1 : count; p->dwentrynumber = 1; p->dwoutof = 1;
    const std::map<std::string,double> values={{"INDICATED ALTITUDE",generation==1?4520.:12000.},{"PRESSURE ALTITUDE",4500.},
        {"KOHLSMAN SETTING HG:1",generation==1?29.92:29.80},{"ATTITUDE INDICATOR PITCH DEGREES",-5.},
        {"ATTITUDE INDICATOR BANK DEGREES",-20.},{"AIRSPEED INDICATED",120.},{"PLANE HEADING DEGREES MAGNETIC",270.},
        {"VERTICAL SPEED",500.},{"TURN INDICATOR RATE",3.},{"L:FIXTURE_IAS",420.5}};
    for (DWORD i=0;i<count;++i) {
        const auto found=values.find(variables[i].first);const double value=found==values.end()?0.:found->second;
        std::memcpy(bytes.data()+40+i*sizeof(double),&value,sizeof(value));
    }
    packets.push_back(bytes); return S_OK;
}
API SimConnect_GetNextDispatch(HANDLE, SIMCONNECT_RECV** data, DWORD* bytes) {
    if (packets.empty()) return E_FAIL;
    current = std::move(packets.front()); packets.pop_front();
    *data = reinterpret_cast<SIMCONNECT_RECV*>(current.data()); *bytes = static_cast<DWORD>(current.size());
    return S_OK;
}
