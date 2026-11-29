param([ValidateRange(1,300)][int]$DurationSeconds=60,
      [ValidateRange(1024,10485760)][int]$MaxBytes=8388608,
      [ValidateRange(1,65535)][int]$Port=7790,
      [string]$OutputPath='')
$ErrorActionPreference='Stop'
if (-not $OutputPath) {
    $rfiData=Join-Path $PSScriptRoot 'test-data'
    if (-not (Test-Path -LiteralPath $rfiData)) { New-Item -ItemType Directory -Path $rfiData | Out-Null }
    $OutputPath=Join-Path $rfiData ('dcs-export-'+(Get-Date -Format 'yyyyMMdd-HHmmss-fff')+'.jsonl')
}
$rfiPath=[IO.Path]::GetFullPath($OutputPath)
$rfiFile=$null
$rfiWriter=$null
$rfiUdp=$null
[long]$rfiBytes=0
[long]$rfiPackets=0
[long]$rfiIgnored=0
try {
    $rfiUdp=[Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new([Net.IPAddress]::Loopback,$Port))
    $rfiUdp.Client.ReceiveTimeout=250
    $rfiFile=[IO.File]::Open($rfiPath,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::Read)
    $rfiWriter=[IO.StreamWriter]::new($rfiFile,[Text.UTF8Encoding]::new($false))
    $rfiWatch=[Diagnostics.Stopwatch]::StartNew()
    Write-Output "Capturing local DCS export on 127.0.0.1:$Port for up to $DurationSeconds seconds. No board is used."
    while ($rfiWatch.Elapsed.TotalSeconds -lt $DurationSeconds) {
        $rfiRemote=[Net.IPEndPoint]::new([Net.IPAddress]::Any,0)
        try { $rfiPacket=$rfiUdp.Receive([ref]$rfiRemote) }
        catch [Net.Sockets.SocketException] {
            if ($_.Exception.SocketErrorCode -eq [Net.Sockets.SocketError]::TimedOut) { continue }
            throw
        }
        if (-not [Net.IPAddress]::IsLoopback($rfiRemote.Address) -or $rfiPacket.Length -gt 512 -or
            @($rfiPacket | Where-Object { $_ -gt 127 }).Count -gt 0) { $rfiIgnored++; continue }
        $rfiRaw=[Text.Encoding]::ASCII.GetString($rfiPacket)
        if ($rfiRaw -notmatch '^RFI_DCS[1234] ') { $rfiIgnored++; continue }
        $rfiLine=([ordered]@{capture_utc_ms=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds();packet=$rfiRaw} | ConvertTo-Json -Compress)
        $rfiSize=[Text.Encoding]::UTF8.GetByteCount($rfiLine)+2
        if ($rfiBytes+$rfiSize -gt $MaxBytes) { break }
        $rfiWriter.WriteLine($rfiLine)
        $rfiBytes+=$rfiSize
        $rfiPackets++
    }
    Write-Output "Saved $rfiPackets packets ($rfiBytes bytes); ignored $rfiIgnored unrelated/oversized packets: $rfiPath"
    if ($rfiPackets -eq 0) { throw 'No DCS export received. Check the export hook, cockpit/mission and whether another receiver owns this port.' }
} finally {
    if ($rfiWriter) { $rfiWriter.Dispose() }
    elseif ($rfiFile) { $rfiFile.Dispose() }
    if ($rfiUdp) { $rfiUdp.Dispose() }
}
