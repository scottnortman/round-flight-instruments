-- Round Instruments experimental read-only export. No cockpit commands.
-- Install in Saved Games\DCS\Scripts and append the documented dofile line to
-- Export.lua. Previous hooks are preserved. Requires DCS's bundled LuaSocket.
if RoundInstrumentsExport then return end
RoundInstrumentsExport = {}

package.path = package.path .. ";.\\LuaSocket\\?.lua"
package.cpath = package.cpath .. ";.\\LuaSocket\\?.dll"
local socket = require("socket")
local previous = {
    start = LuaExportStart,
    frame = LuaExportAfterNextFrame,
    stop = LuaExportStop,
}
local udp, session, sequence, lastSend, lastModel, aircraft
local function epochMs() return math.floor(socket.gettime() * 1000) end
local function nextSession()
    session = math.max((session or 0) + 1, math.floor(socket.gettime() * 1000000))
    sequence = 0
end
local function read(fn)
    if type(fn) ~= "function" then return nil end
    local ok, value = pcall(fn)
    if ok then return value end
end
local function number(value)
    if type(value) ~= "number" or value ~= value or value == math.huge or value == -math.huge then
        return "-"
    end
    return string.format("%.9f", value)
end
local function nameHex(name)
    if type(name) ~= "string" or #name == 0 or #name > 64 then return "00" end
    return (name:gsub(".", function(c) return string.format("%02x", string.byte(c)) end))
end
local function send(state, model, values)
    if not udp then return end
    sequence = sequence + 1
    local hornet = aircraft == "46412d3138435f686f726e6574"
    local missing = hornet and "- - - - - - - - - - - -" or "- - - - -"
    local packet = string.format("%s %.0f %.0f %.0f %.0f %s %s %s",
        hornet and "RFI_DCS2" or "RFI_DCS1", session, sequence, epochMs(),
        math.max(0, math.floor(model * 1000)), aircraft or "00", state, values or missing)
    if #packet <= 512 then udp:send(packet) end
end
local function start()
    if udp then udp:close() end
    udp = assert(socket.udp())
    udp:settimeout(0)
    assert(udp:setpeername("127.0.0.1", 7790))
    nextSession()
    lastSend, lastModel, aircraft = nil, nil, nil
end
local function frame()
    if not udp then return end
    local now = socket.gettime()
    if lastSend and now >= lastSend and now - lastSend < 1 / 60 then return end
    lastSend = now
    local model = read(LoGetModelTime)
    if type(model) ~= "number" or model ~= model or model < 0 or model == math.huge then return end
    local allowed = read(LoIsOwnshipExportAllowed) == true
    local selfData = allowed and read(LoGetSelfData) or nil
    if type(selfData) ~= "table" then selfData = nil end
    local current = nameHex(type(selfData) == "table" and selfData.Name or nil)
    if (aircraft and current ~= aircraft) or (lastModel and model < lastModel) then nextSession() end
    aircraft = current
    local state = selfData and "running" or "loading"
    if selfData and lastModel and model == lastModel then state = "paused" end
    lastModel = model
    if state ~= "running" then send(state, model); return end
    local pitch, bank
    if type(LoGetADIPitchBankYaw) == "function" then
        local ok, p, b = pcall(LoGetADIPitchBankYaw)
        if ok then pitch, bank = p, b end
    end
    local values = {number(pitch), number(bank),
        number(read(LoGetIndicatedAirSpeed)), number(read(LoGetMagneticYaw)),
        number(read(LoGetVerticalVelocity))}
    if selfData.Name == "FA-18C_hornet" then
        local panel = type(GetDevice) == "function" and read(function() return GetDevice(0) end) or nil
        -- Stock Hornet AAU-52 drums, then SAI slip. Keep raw positions on the
        -- wire; the host owns units/decoding. Do not use cabin pressure arg 285.
        for _, argument in ipairs({220, 219, 218, 223, 222, 221, 207}) do
            local value = panel and read(function() return panel:get_argument_value(argument) end) or nil
            values[#values + 1] = number(value)
        end
    end
    send(state, model, table.concat(values, " "))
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
