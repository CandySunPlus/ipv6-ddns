[CmdletBinding()]
param([Parameter(Mandatory)][string]$Upstream)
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
    & ISCC.exe "/DNative=$native" "/DGateway=$work/dist/DDNSGateway" scripts/embedded.iss
    if ($LASTEXITCODE) {throw 'Installer failed'}
} finally {
    Remove-Item -Recurse -Force -LiteralPath $work
}
