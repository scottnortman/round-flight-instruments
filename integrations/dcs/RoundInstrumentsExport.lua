-- Generic read-only DCS exporter. Aircraft bindings are data in
-- Scripts/RoundInstrumentsProfiles.rfi; no aircraft-specific Lua is needed.
if RoundInstrumentsExport then return end
RoundInstrumentsExport = {}
package.path = package.path .. ";.\\LuaSocket\\?.lua"
package.cpath = package.cpath .. ";.\\LuaSocket\\?.dll"
local socket = require("socket")
local previous = {start=LuaExportStart, frame=LuaExportAfterNextFrame, stop=LuaExportStop}
local udp, session, sequence, lastSend, lastModel, aircraft, active
local profiles, loadedText, lastProfileRead = {}, nil, nil
local exports = {pitch=true, bank=true, ias=true, magnetic_heading=true, vsi=true,
    msl=true, mach=true, slip=true, true_heading=true, tas=true, agl=true, atmosphere_pressure=true}
local function epochMs() return math.floor(socket.gettime()*1000) end
local function nextSession()
    session=math.max((session or 0)+1,math.floor(socket.gettime()*1000000)); sequence=0
end
local function read(fn)
    if type(fn)~="function" then return nil end
    local ok,value=pcall(fn);if ok then return value end
end
local function number(value)
    if type(value)~="number" or value~=value or value==math.huge or value==-math.huge then return "-" end
    return string.format("%.9f",value)
end
local function nameHex(name)
    if type(name)~="string" or #name==0 or #name>64 then return "00" end
    return (name:gsub(".",function(c)return string.format("%02x",string.byte(c))end))
end
-- A bounded declarative grammar, never loadstring/dofile on imported data.
function RoundInstrumentsExport.load_profiles(text)
    local parsed,count={},0
    if type(text)~="string" or #text>1048576 or text:find("[^\032-\126\r\n\t]") then return false end
    local first=true
    for line in text:gmatch("[^\r\n]+") do
        if line:match("%S") then
            if first then if line~="RFI_BINDINGS1" then return false end; first=false
            else
                local w={};for word in line:gmatch("%S+") do w[#w+1]=word end
                local n=tonumber(w[4]);local name=w[2];local fingerprint=w[3]
                if w[1]~="P1" or not name or #name==0 or #name>128 or #name%2~=0 or name:find("[^0-9a-f]")
                    or not fingerprint or #fingerprint~=8 or fingerprint:find("[^0-9a-f]")
                    or not n or n%1~=0 or n<1 or n>16 or #w~=4+n or parsed[name] then return false end
                local readers={}
                for i=1,n do
                    local token=w[4+i]
                    if exports[token] then readers[i]={name=token}
                    else
                        local device,arg=token:match("^a:(%d+):(%d+)$")
                        device,arg=tonumber(device),tonumber(arg)
                        if not device or device>255 or not arg or arg>6550 then return false end
                        readers[i]={device=device,argument=arg}
                    end
                end
                parsed[name]={fingerprint=fingerprint,readers=readers};count=count+1
                if count>8192 then return false end
            end
        end
    end
    if first then return false end
    profiles=parsed
    return true
end
local function refreshProfiles(now)
    if lastProfileRead and now-lastProfileRead>=0 and now-lastProfileRead<1 then return end
    lastProfileRead=now
    if not lfs or type(lfs.writedir)~="function" or not io or type(io.open)~="function" then return end
    local file=io.open(lfs.writedir().."Scripts/RoundInstrumentsProfiles.rfi","rb")
    local text=file and file:read(1048577) or ""
    if file then file:close() end
    if text~=loadedText then
        if not RoundInstrumentsExport.load_profiles(text) then
            profiles={};RoundInstrumentsExport.lastError="Invalid/missing aircraft binding data; generic readings only"
        end
        loadedText=text
        if session then nextSession() end
    end
end
local function send(state,model,values)
    if not udp then return end
    sequence=sequence+1
    if not values then
        local missing={};for i=1,active and #active.readers or 5 do missing[i]="-" end
        values=table.concat(missing," ")
    end
    local tag=active and ("RFI_DCS4 %.0f %.0f %.0f %.0f %s %s %s %s") or ("RFI_DCS1 %.0f %.0f %.0f %.0f %s %s %s")
    local packet
    if active then packet=string.format(tag,session,sequence,epochMs(),math.max(0,math.floor(model*1000)),aircraft or "00",state,active.fingerprint,values)
    else packet=string.format(tag,session,sequence,epochMs(),math.max(0,math.floor(model*1000)),aircraft or "00",state,values) end
    if #packet<=512 then udp:send(packet) end
end
local function start()
    if udp then udp:close() end
    udp=assert(socket.udp());udp:settimeout(0);assert(udp:setpeername("127.0.0.1",7790))
    nextSession();lastSend,lastModel,aircraft,active,lastProfileRead=nil,nil,nil,nil,nil
end
local function frame()
    if not udp then return end
    local now=socket.gettime()
    if lastSend and now>=lastSend and now-lastSend<1/60 then return end
    lastSend=now;refreshProfiles(now)
    local model=read(LoGetModelTime)
    if type(model)~="number" or model~=model or model<0 or model==math.huge then return end
    local allowed=read(LoIsOwnshipExportAllowed)==true
    local selfData=allowed and read(LoGetSelfData) or nil
    if type(selfData)~="table" then selfData=nil end
    local current=nameHex(selfData and selfData.Name)
    if (aircraft and current~=aircraft) or (lastModel and model<lastModel) then nextSession() end
    aircraft=current
    -- Identity is always sent as reported by DCS; "*" is the reserved
    -- read plan for aircraft without an exact binding in the catalog.
    active=profiles[current] or (current~="00" and profiles["2a"] or nil)
    local state=selfData and "running" or "loading"
    if selfData and lastModel and model==lastModel then state="paused" end
    lastModel=model
    if state~="running" then send(state,model);return end
    local pitch,bank
    if type(LoGetADIPitchBankYaw)=="function" then
        local ok,p,b=pcall(LoGetADIPitchBankYaw);if ok then pitch,bank=p,b end
    end
    local values={}
    if active then
        local native={pitch=pitch,bank=bank,ias=read(LoGetIndicatedAirSpeed),
            magnetic_heading=read(LoGetMagneticYaw),vsi=read(LoGetVerticalVelocity)}
        local functions={msl=LoGetAltitudeAboveSeaLevel,mach=LoGetMachNumber,
            slip=LoGetSlipBallPosition,tas=LoGetTrueAirSpeed,agl=LoGetAltitudeAboveGroundLevel,
            atmosphere_pressure=LoGetBasicAtmospherePressure}
        for _,reader in ipairs(active.readers) do
            local value
            if reader.name then
                if reader.name=="true_heading" then value=selfData.Heading
                elseif native[reader.name]~=nil then value=native[reader.name]
                else value=read(functions[reader.name]) end
            else
                local device=type(GetDevice)=="function" and read(function()return GetDevice(reader.device)end) or nil
                value=device and read(function()return device:get_argument_value(reader.argument)end) or nil
            end
            values[#values+1]=number(value)
        end
    else values={number(pitch),number(bank),number(read(LoGetIndicatedAirSpeed)),number(read(LoGetMagneticYaw)),number(read(LoGetVerticalVelocity))} end
    send(state,model,table.concat(values," "))
end
local function stop()
    if udp then send("disconnected", lastModel or 0); udp:close(); udp = nil end
end
local reported = {}
local function invoke(fn, label)
    if type(fn) ~= "function" then return end
    local ok, err = pcall(fn)
    if not ok and not reported[label] then
        reported[label] = true
        RoundInstrumentsExport.lastError = label .. ": " .. tostring(err)
        if log and type(log.write) == "function" then
            pcall(log.write, "RoundInstruments", log.ERROR or 1, RoundInstrumentsExport.lastError)
        end
    end
end
function LuaExportStart() invoke(previous.start, "previous start"); invoke(start, "start") end
function LuaExportAfterNextFrame() invoke(previous.frame, "previous frame"); invoke(frame, "frame") end
function LuaExportStop() invoke(stop, "stop"); invoke(previous.stop, "previous stop") end
