param([string]$SdkRoot='C:\MSFS SDK', [switch]$IncludeSdkRuntime, [switch]$IncludeJetFirmware, [string]$JetFirmwarePackage='', [string]$NativeTargetDir='', [string]$OutputDir='', [Parameter(Mandatory=$true)][ValidatePattern('^[A-Fa-f0-9]{64}$')][string]$FirmwareElfSha256)
$ErrorActionPreference='Stop'
$rfiRoot=Split-Path $PSScriptRoot -Parent
$rfiCompiler=Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'
if ($JetFirmwarePackage -and -not $IncludeJetFirmware) { throw 'JetFirmwarePackage requires IncludeJetFirmware.' }
if (-not (Test-Path -LiteralPath $rfiCompiler)) { throw 'Install Inno Setup 6 first: winget install --id JRSoftware.InnoSetup --exact' }
$rfiPreviousSdk=$env:MSFS_SDK
$rfiPreviousTarget=$env:CARGO_TARGET_DIR
$rfiPreviousFlags=$env:RUSTFLAGS
$rfiPreviousEncodedFlags=$env:CARGO_ENCODED_RUSTFLAGS
Push-Location $rfiRoot
try {
    $rfiJetFirmware=$null
    if ($IncludeJetFirmware) {
        if ($JetFirmwarePackage) {
            $rfiReuse=([IO.Path]::GetFullPath($JetFirmwarePackage))
            $rfiPreviousInfo=Get-Content -LiteralPath (Join-Path $rfiReuse 'release-info.json') -Raw | ConvertFrom-Json
            $rfiPreviousManifest=Get-Content -LiteralPath (Join-Path $rfiReuse 'manifest.json') -Raw | ConvertFrom-Json
            foreach ($rfiFile in @('application.bin','bootloader.bin','partition-table.bin','partitions.csv','rfi-console.elf')) {
                $rfiRecord=@($rfiPreviousManifest.files | Where-Object { $_.path.Replace('\','/') -eq ('firmware/'+$rfiFile) })
                if ($rfiRecord.Count -ne 1 -or (Get-FileHash -LiteralPath (Join-Path $rfiReuse ('firmware\'+$rfiFile))).Hash -ne $rfiRecord[0].sha256) { throw "Changed reusable firmware file: $rfiFile" }
            }
            $rfiJetFirmware=[pscustomobject]@{sha256=$rfiPreviousInfo.jet_firmware_elf_sha256;reuse=$rfiReuse}
            if ((Get-FileHash -LiteralPath (Join-Path $rfiReuse 'firmware\rfi-console.elf')).Hash -ne $rfiJetFirmware.sha256) { throw 'Reusable firmware ELF does not match its recorded image.' }
        } else {
            & (Join-Path $PSScriptRoot 'Build-Console.ps1')
            $rfiJetFirmware=Get-Content -LiteralPath 'D:\rfi-c\console-build-artifacts.json' -Raw | ConvertFrom-Json
            if ($rfiJetFirmware.watchdog_self_test -or (Get-FileHash -LiteralPath $rfiJetFirmware.executable).Hash -ne $rfiJetFirmware.sha256) { throw 'Jet firmware artifact verification failed' }
        }
    }
    $env:MSFS_SDK=$SdkRoot
    if (-not $NativeTargetDir) { $NativeTargetDir=if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $rfiRoot 'target' } }
    $rfiTarget=[IO.Path]::GetFullPath($NativeTargetDir)
    $env:CARGO_TARGET_DIR=$rfiTarget
    if ($env:CARGO_ENCODED_RUSTFLAGS) {
        $env:CARGO_ENCODED_RUSTFLAGS += [char]31 + '-C' + [char]31 + 'target-feature=+crt-static'
    } else { $env:RUSTFLAGS=($env:RUSTFLAGS+' -C target-feature=+crt-static').Trim() }
    $rfiMetadata = (& cargo metadata --no-deps --format-version 1 --locked | ConvertFrom-Json)
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read package metadata' }
    $rfiVersion=($rfiMetadata.packages | Where-Object name -eq 'instrument-tray').version
    if ($rfiVersion -notmatch '^(\d+)\.(\d+)\.(\d+)-test\.(\d+)$') { throw 'Expected a versioned test release' }
    $rfiInstallerVersion=$Matches[1]+'.'+$Matches[2]+'.'+$Matches[3]+'.'+$Matches[4]
    $rfiHostGuide=Join-Path $rfiRoot ('docs\HOST-TEST-'+$Matches[4]+'.md')
    $rfiOut=if ($OutputDir) { [IO.Path]::GetFullPath($OutputDir) } else { Join-Path $rfiRoot ('artifacts\windows-driver-'+(Get-Date -Format 'yyyyMMdd-HHmmss-fff')) }
    if ((Test-Path -LiteralPath $rfiOut) -and @(Get-ChildItem -LiteralPath $rfiOut -Force).Count -gt 0) {
        throw 'Choose a new or empty output directory; existing packages are preserved.'
    }
    cargo build -p instrument-tray -p instrument-connector -p desktop-cli --bins --features instrument-connector/msfs --release --locked --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { throw 'Windows driver build failed' }
    $rfiStage=Join-Path $rfiOut 'package'
    New-Item -ItemType Directory -Path $rfiStage | Out-Null
    foreach ($rfiName in @('instrument-tray.exe','instrument-profile-editor.exe','instrument-connector.exe','desktop-cli.exe')) {
        Copy-Item -LiteralPath (Join-Path $rfiTarget "x86_64-pc-windows-msvc\release\$rfiName") -Destination $rfiStage
    }
    if ($IncludeSdkRuntime) {
        $rfiRuntime = Join-Path $SdkRoot 'SimConnect SDK\lib\SimConnect.dll'
        Copy-Item -LiteralPath $rfiRuntime -Destination $rfiStage
        Copy-Item -LiteralPath (Join-Path $SdkRoot 'Licenses\MSFS SDK EULA.pdf') -Destination (Join-Path $rfiStage 'MICROSOFT-SDK-LICENSE.pdf')
        'Unmodified Microsoft SimConnect runtime from the installed MSFS 2020 SDK. Microsoft terms apply; Apache-2.0 does not relicense it. Project maintainer confirmed permission to include this DLL on 2026-11-03. Preserve the accompanying Microsoft license and this notice.' | Set-Content -LiteralPath (Join-Path $rfiStage 'MICROSOFT-RUNTIME.txt') -Encoding ASCII
    }
    foreach ($rfiName in @('LICENSE','NOTICE','THIRD-PARTY-NOTICES.md')) {
        Copy-Item -LiteralPath (Join-Path $rfiRoot $rfiName) -Destination $rfiStage
    }
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Export-Diagnostics.ps1') -Destination $rfiStage
    foreach ($rfiGuide in @('START-HERE.md','START-HERE.txt','TEST-INSTRUCTIONS.md')) {
        Copy-Item -LiteralPath $rfiHostGuide -Destination (Join-Path $rfiStage $rfiGuide)
    }
    Copy-Item -LiteralPath (Join-Path $rfiRoot 'docs\DCS-HARDWARE-SETUP.md') -Destination (Join-Path $rfiStage 'DCS-HARDWARE-SETUP.txt')
    $rfiDcs=Join-Path $rfiStage 'dcs'
    New-Item -ItemType Directory -Path $rfiDcs | Out-Null
    foreach ($rfiFile in @('Install-DCS-Export.ps1','RoundInstrumentsExport.lua','RoundInstrumentsProfiles.rfi','Capture-DCS-Export.ps1')) {
        Copy-Item -LiteralPath (Join-Path $rfiRoot ('integrations\dcs\'+$rfiFile)) -Destination $rfiDcs
    }
    $rfiGuides=Join-Path $rfiStage 'guides'
    New-Item -ItemType Directory -Path $rfiGuides | Out-Null
    foreach ($rfiGuide in @('DEMO.md','CONSOLIDATED.md','DEBUG.md','PROFILE-EDITOR.md','MSFS-TEST-13.md','DCS-FA18C-QUALIFICATION.md','DCS-F15C-TEST.md','AIRCRAFT-PROFILE-BINDINGS.md')) {
        Copy-Item -LiteralPath (Join-Path $rfiRoot ('docs\'+$rfiGuide)) -Destination $rfiGuides
    }
    if ($IncludeJetFirmware) {
        $rfiFirmwareDir=Join-Path $rfiStage 'firmware'
        New-Item -ItemType Directory -Path $rfiFirmwareDir | Out-Null
        if ($JetFirmwarePackage) {
            foreach ($rfiFile in @('application.bin','bootloader.bin','partition-table.bin','partitions.csv','rfi-console.elf')) {
                Copy-Item -LiteralPath (Join-Path $rfiJetFirmware.reuse ('firmware\'+$rfiFile)) -Destination (Join-Path $rfiFirmwareDir $rfiFile)
            }
            python (Join-Path $PSScriptRoot 'partition_layout.py') --csv (Join-Path $rfiFirmwareDir 'partitions.csv') --binary (Join-Path $rfiFirmwareDir 'partition-table.bin')
            if ($LASTEXITCODE -ne 0) { throw 'Reused firmware partition verification failed' }
        } else {
        python (Join-Path $PSScriptRoot 'partition_layout.py') --csv $rfiJetFirmware.partition_csv --binary $rfiJetFirmware.partition_binary --sdkconfig $rfiJetFirmware.sdkconfig
        if ($LASTEXITCODE -ne 0) { throw 'Jet firmware partition verification failed' }
        foreach ($rfiArtifact in @('bootloader','partition_csv','partition_binary')) {
            if ((Get-FileHash -LiteralPath $rfiJetFirmware.$rfiArtifact).Hash -ne $rfiJetFirmware.($rfiArtifact + '_sha256')) { throw "Changed jet firmware artifact: $rfiArtifact" }
        }
        espflash save-image --skip-update-check --chip esp32s3 --flash-size 16mb --partition-table $rfiJetFirmware.partition_csv $rfiJetFirmware.executable (Join-Path $rfiFirmwareDir 'application.bin')
        if ($LASTEXITCODE -ne 0) { throw 'Jet firmware image generation failed' }
        Copy-Item -LiteralPath $rfiJetFirmware.bootloader -Destination (Join-Path $rfiFirmwareDir 'bootloader.bin')
        Copy-Item -LiteralPath $rfiJetFirmware.partition_binary -Destination (Join-Path $rfiFirmwareDir 'partition-table.bin')
        Copy-Item -LiteralPath $rfiJetFirmware.partition_csv -Destination (Join-Path $rfiFirmwareDir 'partitions.csv')
        Copy-Item -LiteralPath $rfiJetFirmware.executable -Destination (Join-Path $rfiFirmwareDir 'rfi-console.elf')
        }
        $rfiScriptDir=Join-Path $rfiStage 'scripts'
        New-Item -ItemType Directory -Path $rfiScriptDir | Out-Null
        foreach ($rfiScript in @('flash_test_firmware.py','partition_layout.py')) {
            Copy-Item -LiteralPath (Join-Path $PSScriptRoot $rfiScript) -Destination $rfiScriptDir
        }
        Copy-Item -LiteralPath (Join-Path $rfiRoot 'docs\FLASH-JET-FIRMWARE.md') -Destination (Join-Path $rfiStage 'FLASH-INSTRUCTIONS.md')
    }
    [ordered]@{version=$rfiVersion;installer_version=$rfiInstallerVersion;target='x86_64-pc-windows-msvc';c_runtime='static';screens=8;simulators=@('msfs2020','dcs');dcs_controls='read-only';dcs_live_qualification='pending';profile_delivery='exact-aircraft-match-or-manual-session-acknowledged';profile_schema=2;firmware_reused=[bool]$JetFirmwarePackage;firmware_update_required_for=@('F-15C Mach','F-15C MSL altitude','DCS reference pressure and estimated pressure altitude');jet_firmware_included=[bool]$IncludeJetFirmware;jet_firmware_elf_sha256=$(if ($rfiJetFirmware) {$rfiJetFirmware.sha256} else {$null});required_firmware='Existing v0.2.0 T2+G1 for original gauges; J1 for Mach/MSL; A1 for DCS pressure';qualified_baseline_firmware_elf_sha256=$FirmwareElfSha256.ToUpperInvariant();menu_hold_ms=1000} |
        ConvertTo-Json | Set-Content -LiteralPath (Join-Path $rfiStage 'release-info.json') -Encoding UTF8
    Copy-Item -LiteralPath (Join-Path $rfiRoot 'profiles') -Destination (Join-Path $rfiStage 'aircraft-profiles') -Recurse
    python (Join-Path $PSScriptRoot 'snapshot_sources.py') $rfiStage instrument-connector/msfs
    if ($LASTEXITCODE -ne 0) { throw 'Source snapshot failed' }
    python (Join-Path $PSScriptRoot 'package_native_dependencies.py') $rfiStage
    if ($LASTEXITCODE -ne 0) { throw 'Dependency packaging failed' }
    $rfiFiles=Get-ChildItem -LiteralPath $rfiStage -Recurse -File | ForEach-Object {
        [ordered]@{path=$_.FullName.Substring($rfiStage.Length+1);sha256=(Get-FileHash -LiteralPath $_.FullName).Hash}
    }
    [ordered]@{component='windows-instrument-driver';version=$rfiVersion;target='x86_64-pc-windows-msvc';c_runtime='static';base_commit=(git rev-parse HEAD);branch=(git branch --show-current);working_tree_modified=[bool](git status --porcelain);firmware_required='T2 + active-only control claim';runtime_included=[bool]$IncludeSdkRuntime;runtime_source_sdk=(Get-Content (Join-Path $SdkRoot 'version.txt') -Raw).Trim();files=@($rfiFiles)} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $rfiStage 'manifest.json') -Encoding UTF8
    & $rfiCompiler /Q "/DPackageDir=$rfiStage" "/DOutputDir=$rfiOut" "/DReleaseVersion=$rfiVersion" "/DInstallerVersion=$rfiInstallerVersion" (Join-Path $rfiRoot 'installer\round-instruments.iss')
    if ($LASTEXITCODE -ne 0) { throw 'Installer compilation failed' }
    Get-ChildItem -LiteralPath $rfiOut -Filter '*.exe' | Get-FileHash
    Write-Output "Driver installer: $rfiOut"
} finally { $env:MSFS_SDK=$rfiPreviousSdk; $env:CARGO_TARGET_DIR=$rfiPreviousTarget; $env:RUSTFLAGS=$rfiPreviousFlags; $env:CARGO_ENCODED_RUSTFLAGS=$rfiPreviousEncodedFlags; Pop-Location }
