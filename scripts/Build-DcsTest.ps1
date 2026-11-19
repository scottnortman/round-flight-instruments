param([string]$OutputDir='', [string]$NativeTargetDir='')
$ErrorActionPreference='Stop'
$rfiRoot=Split-Path $PSScriptRoot -Parent
$rfiPreviousTarget=$env:CARGO_TARGET_DIR
$rfiPreviousFlags=$env:RUSTFLAGS
$rfiPreviousEncodedFlags=$env:CARGO_ENCODED_RUSTFLAGS
Push-Location $rfiRoot
try {
    if ($NativeTargetDir) { $env:CARGO_TARGET_DIR=[IO.Path]::GetFullPath($NativeTargetDir) }
    $rfiTarget=if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $rfiRoot 'target' }
    $rfiOut=if ($OutputDir) { [IO.Path]::GetFullPath($OutputDir) } else { Join-Path $rfiRoot ('artifacts\dcs-hornet-test-'+(Get-Date -Format 'yyyyMMdd-HHmmss-fff')) }
    if (((Test-Path -LiteralPath $rfiOut) -and @(Get-ChildItem -LiteralPath $rfiOut -Force).Count -gt 0) -or
        (Test-Path -LiteralPath ($rfiOut+'.zip'))) { throw 'Choose a new output path; previous packages are preserved.' }
    if ($env:CARGO_ENCODED_RUSTFLAGS) {
        $env:CARGO_ENCODED_RUSTFLAGS += [char]31 + '-C' + [char]31 + 'target-feature=+crt-static'
    } else { $env:RUSTFLAGS=($env:RUSTFLAGS+' -C target-feature=+crt-static').Trim() }
    cargo build -p instrument-connector -p desktop-cli --release --locked --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { throw 'DCS native build failed' }
    New-Item -ItemType Directory -Path $rfiOut -Force | Out-Null
    foreach ($rfiName in @('instrument-connector.exe','desktop-cli.exe')) {
        Copy-Item -LiteralPath (Join-Path $rfiTarget ('x86_64-pc-windows-msvc\release\'+$rfiName)) -Destination $rfiOut
    }
    foreach ($rfiName in @('LICENSE','NOTICE','THIRD-PARTY-NOTICES.md')) {
        Copy-Item -LiteralPath (Join-Path $rfiRoot $rfiName) -Destination $rfiOut
    }
    foreach ($rfiFile in (Get-ChildItem -LiteralPath (Join-Path $rfiRoot 'integrations\dcs') -File)) {
        Copy-Item -LiteralPath $rfiFile.FullName -Destination $rfiOut
    }
    Copy-Item -LiteralPath (Join-Path $rfiRoot 'docs\DCS-REMOTE-TEST.md') -Destination (Join-Path $rfiOut 'START-HERE.md')
    Copy-Item -LiteralPath (Join-Path $rfiRoot 'docs\DCS-FA18C-QUALIFICATION.md') -Destination $rfiOut
    python (Join-Path $PSScriptRoot 'snapshot_sources.py') $rfiOut none
    if ($LASTEXITCODE -ne 0) { throw 'Source snapshot failed' }
    python (Join-Path $PSScriptRoot 'package_native_dependencies.py') $rfiOut 'instrument-connector,desktop-cli' --without-msfs
    if ($LASTEXITCODE -ne 0) { throw 'Dependency packaging failed' }
    $rfiFiles=@(Get-ChildItem -LiteralPath $rfiOut -File -Recurse | ForEach-Object {
        [ordered]@{path=$_.FullName.Substring($rfiOut.Length+1).Replace('\','/');sha256=(Get-FileHash -LiteralPath $_.FullName).Hash;bytes=$_.Length}
    })
    [ordered]@{component='dcs-hornet-readonly-test';base_commit=(git rev-parse HEAD);branch=(git branch --show-current);
        working_tree_modified=[bool](git status --porcelain);target='x86_64-pc-windows-msvc';c_runtime='static';
        msfs_enabled=$false;firmware_included=$false;simulator_install_required_on_developer_pc=$false;
        files=$rfiFiles} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $rfiOut 'manifest.json') -Encoding UTF8
    $rfiSums=@($rfiFiles | ForEach-Object { $_.sha256+'  '+$_.path })
    $rfiSums+=((Get-FileHash -LiteralPath (Join-Path $rfiOut 'manifest.json')).Hash+'  manifest.json')
    $rfiSums | Set-Content -LiteralPath (Join-Path $rfiOut 'CONTENTS-SHA256SUMS.txt') -Encoding ASCII
    Compress-Archive -Path (Join-Path $rfiOut '*') -DestinationPath ($rfiOut+'.zip')
    ((Get-FileHash -LiteralPath ($rfiOut+'.zip')).Hash+'  '+(Split-Path ($rfiOut+'.zip') -Leaf)) |
        Set-Content -LiteralPath (Join-Path (Split-Path $rfiOut -Parent) ((Split-Path $rfiOut -Leaf)+'-SHA256SUMS.txt')) -Encoding ASCII
    Write-Output ('DCS simulator-PC package: '+$rfiOut+'.zip')
} finally {
    $env:CARGO_TARGET_DIR=$rfiPreviousTarget
    $env:RUSTFLAGS=$rfiPreviousFlags
    $env:CARGO_ENCODED_RUSTFLAGS=$rfiPreviousEncodedFlags
    Pop-Location
}
