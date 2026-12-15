[CmdletBinding()]
param([Parameter(Mandatory)][string]$Upstream, [switch]$StageOnly)
$ErrorActionPreference='Stop'
$Upstream=(Resolve-Path $Upstream).Path
Set-Location "$PSScriptRoot/.."
python scripts/check-tailremote.py --apply-locked $Upstream
if ($LASTEXITCODE) {throw 'Upstream verification failed'}
cargo build --locked --release
if ($LASTEXITCODE) {throw 'DDNS build failed'}
$work=Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $work | Out-Null
try {
    & "$Upstream/windows/build.ps1" -Embedded -Cache $work | Out-Host
    $native="$work/build-x64/Release"
    python -m PyInstaller --clean --onedir --console --name DDNSGateway --workpath "$work/work" --distpath "$work/dist" --specpath $work "$Upstream/gateway/embedded.py"
    if ($LASTEXITCODE) {throw 'Gateway build failed'}
    $stage=Join-Path $work 'stage'
    $helpers=Join-Path $stage 'Helpers'
    New-Item -ItemType Directory -Path $helpers -Force | Out-Null
    Copy-Item 'target/release/ipv6-ddns.exe' "$stage/IPv6-DDNS.exe"
    foreach ($item in 'TailRemote.exe','Web','LICENSE','THIRD_PARTY_LICENSES.md') {
        Copy-Item "$native/$item" $helpers -Recurse
    }
    Copy-Item "$work/dist/DDNSGateway" $helpers -Recurse
    python scripts/check-stage.py win $stage
    if ($LASTEXITCODE) {throw 'Invalid staging tree'}
    if ($StageOnly) {
        $output=Join-Path $PWD ("dist/stage-" + [guid]::NewGuid().ToString())
        New-Item -ItemType Directory -Path $output -Force | Out-Null
        Copy-Item "$stage/*" $output -Recurse
        python scripts/check-stage.py win $output
        if ($LASTEXITCODE) {throw 'Invalid copy'}
        Write-Output $output
        return
    }
    & ISCC.exe "/DStage=$stage" scripts/embedded.iss
    if ($LASTEXITCODE) {throw 'Installer failed'}
} finally {
    Remove-Item -Recurse -Force -LiteralPath $work
}
