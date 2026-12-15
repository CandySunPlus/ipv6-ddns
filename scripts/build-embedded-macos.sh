#!/bin/bash
# Stage only. No Developer ID credentials in this job.
set -euo pipefail
src=$(cd "${1:?fresh pinned TailRemote checkout}" && pwd)
cd "$(dirname "$0")/.."
python3 scripts/check-tailremote.py --apply-locked "$src"
sh scripts/package-macos.sh --stage-only
(
  cd "$src"
  ./tailrtc/scripts/build_mbedtls_min.sh
  DDNS_EMBEDDED=1 STAGE_UNSIGNED=1 bash macos/build.sh --release
)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
python3 -m PyInstaller --clean --onedir --windowed --name DDNSGateway \
  --osx-bundle-identifier com.ipv6ddns.gateway --workpath "$tmp/work" \
  --distpath "$tmp/dist" --specpath "$tmp" "$src/gateway/embedded.py"
outer="dist/IPv6 DDNS.app/Contents"
helpers="$outer/Helpers"
mkdir -p "$helpers/TailRemote.app/Contents"
for part in MacOS Resources Info.plist; do
  ditto "$src/macos/.build/TailRemote.app/Contents/$part" "$helpers/TailRemote.app/Contents/$part"
done
ditto "$tmp/dist/DDNSGateway.app" "$helpers/DDNSGateway.app"
plutil -replace LSMinimumSystemVersion -string 13.0 "$outer/Info.plist"
plutil -replace LSUIElement -bool YES "$helpers/DDNSGateway.app/Contents/Info.plist"
cp "$src/LICENSE" "$outer/Resources/TailRemote-LICENSE"
cp "$src/THIRD_PARTY_LICENSES.md" "$outer/Resources/"
python3 scripts/check-stage.py mac "dist/IPv6 DDNS.app"
