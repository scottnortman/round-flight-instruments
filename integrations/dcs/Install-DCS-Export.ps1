param([Parameter(Mandatory=$true)][string]$SavedGamesDirectory,
      [switch]$RequireDcsDirectory, [switch]$RequireDcsClosed, [switch]$RefreshExisting)
$ErrorActionPreference='Stop'
$rfiSource=Join-Path $PSScriptRoot 'RoundInstrumentsExport.lua'
$rfiProfileSource=Join-Path $PSScriptRoot 'RoundInstrumentsProfiles.rfi'
if (-not (Test-Path -LiteralPath $rfiProfileSource -PathType Leaf)) { throw 'Keep this installer beside RoundInstrumentsProfiles.rfi.' }
if (-not (Test-Path -LiteralPath $rfiSource -PathType Leaf)) { throw 'Keep this installer beside RoundInstrumentsExport.lua.' }
$rfiSaved=(Resolve-Path -LiteralPath $SavedGamesDirectory).Path
if (-not (Test-Path -LiteralPath $rfiSaved -PathType Container)) { throw 'Specify the actual DCS Saved Games directory.' }
if ($RequireDcsClosed -and (Get-Process -Name 'DCS' -ErrorAction SilentlyContinue)) {
    throw 'Close DCS completely before setting up its export, then try again.'
}
if ($RequireDcsDirectory -and (-not (Test-Path -LiteralPath (Join-Path $rfiSaved 'Config') -PathType Container) -or
    -not (Test-Path -LiteralPath (Join-Path $rfiSaved 'Logs') -PathType Container))) {
    throw 'Choose the DCS folder inside Saved Games, containing Config and Logs. Do not select Scripts, Saved Games itself, or the DCS game installation. Start and close DCS once if these folders do not exist yet.'
}
$rfiScripts=Join-Path $rfiSaved 'Scripts'
if (-not (Test-Path -LiteralPath $rfiScripts)) { New-Item -ItemType Directory -Path $rfiScripts | Out-Null }
if ((Get-Item -LiteralPath $rfiScripts).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Scripts must be a regular directory.' }
$rfiExport=Join-Path $rfiScripts 'Export.lua'
$rfiAdapter=Join-Path $rfiScripts 'RoundInstrumentsExport.lua'
$rfiProfiles=Join-Path $rfiScripts 'RoundInstrumentsProfiles.rfi'
foreach ($rfiPath in @($rfiExport,$rfiAdapter,$rfiProfiles)) {
    if ((Test-Path -LiteralPath $rfiPath) -and ((Get-Item -LiteralPath $rfiPath).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Export files must not be links or reparse points.'
    }
}
[byte[]]$rfiOriginal=@()
if (Test-Path -LiteralPath $rfiExport) { $rfiOriginal=[IO.File]::ReadAllBytes($rfiExport) }
if ($rfiOriginal.Length -gt 1MB) { throw 'Export.lua is unexpectedly large; inspect it manually.' }
if ($rfiOriginal.Length -ge 2 -and (($rfiOriginal[0] -eq 255 -and $rfiOriginal[1] -eq 254) -or ($rfiOriginal[0] -eq 254 -and $rfiOriginal[1] -eq 255))) {
    throw 'UTF-16 Export.lua is unsupported; inspect its encoding before installation.'
}
$rfiText=[Text.Encoding]::UTF8.GetString($rfiOriginal)
$rfiLoaderPattern='(?m)^[ \t\uFEFF]*dofile[ \t]*\([ \t]*lfs\.writedir\(\)[ \t]*\.\.[ \t]*["'']Scripts[/\\]RoundInstrumentsExport\.lua["''][ \t]*\)'
$rfiHasLoader=[regex]::IsMatch($rfiText,$rfiLoaderPattern)
if ($RefreshExisting -and (-not $rfiHasLoader -or -not (Test-Path -LiteralPath $rfiAdapter -PathType Leaf))) {
    throw 'The existing Round Instruments export hook was disabled or removed. Use Set up DCS export to enable it.'
}
$rfiBlock="`r`n-- BEGIN Round Flight Instruments DCS export`r`ndofile(lfs.writedir() .. `"Scripts/RoundInstrumentsExport.lua`")`r`n-- END Round Flight Instruments DCS export`r`n"
$rfiBackup=Join-Path (Join-Path $rfiScripts 'RoundInstruments-backups') ((Get-Date -Format 'yyyyMMdd-HHmmss-fff')+'-'+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $rfiBackup | Out-Null
foreach ($rfiPath in @($rfiExport,$rfiAdapter)) {
    if (Test-Path -LiteralPath $rfiPath) { Copy-Item -LiteralPath $rfiPath -Destination $rfiBackup }
}
Copy-Item -LiteralPath $rfiSource -Destination $rfiAdapter -Force
if (-not (Test-Path -LiteralPath $rfiProfiles)) {
    Copy-Item -LiteralPath $rfiProfileSource -Destination $rfiProfiles
}
if (-not $rfiHasLoader) {
    # Preserve every pre-existing byte, including encoding/BOM and line endings.
    $rfiExtra=[Text.Encoding]::ASCII.GetBytes($rfiBlock)
    $rfiCombined=New-Object byte[] ($rfiOriginal.Length+$rfiExtra.Length)
    [Array]::Copy($rfiOriginal,0,$rfiCombined,0,$rfiOriginal.Length)
    [Array]::Copy($rfiExtra,0,$rfiCombined,$rfiOriginal.Length,$rfiExtra.Length)
    $rfiTemp=Join-Path $rfiScripts ('Export.rfi-'+[guid]::NewGuid().ToString('N')+'.tmp')
    [IO.File]::WriteAllBytes($rfiTemp,$rfiCombined)
    Move-Item -LiteralPath $rfiTemp -Destination $rfiExport -Force
}
Write-Output "Export installed in $rfiScripts"
Write-Output "Previous files preserved in $rfiBackup"
Write-Output 'Existing export hooks remain. To disable this adapter, remove its dofile line from Export.lua.'
