#!/bin/bash
set -euo pipefail
umask 077
missing=0
for key in MACOS_CERT_P12 MACOS_CERT_PASSWORD APPLE_TEAM_ID APPLE_ID APPLE_APP_PASSWORD; do
    if [[ -z ${!key:-} ]]; then
        echo "::error::Missing required secret $key"
        missing=1
    fi
done
[[ $missing == 0 ]] || exit 1
[[ $APPLE_TEAM_ID =~ ^[A-Z0-9]{10}$ && $# -gt 0 ]]
tmp=$(mktemp -d)
kc="$tmp/release.keychain-db"
cleanup() {
    security delete-keychain "$kc" >/dev/null 2>&1 || true
    rm -rf "$tmp"
}
trap cleanup EXIT
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$kc"
security unlock-keychain -p "$password" "$kc"
printf '%s' "$MACOS_CERT_P12" | base64 -D > "$tmp/cert.p12"
security import "$tmp/cert.p12" -P "$MACOS_CERT_PASSWORD" -T /usr/bin/codesign -k "$kc" >/dev/null
rm "$tmp/cert.p12"
unset MACOS_CERT_P12 MACOS_CERT_PASSWORD
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$kc" >/dev/null
identity=$(security find-identity -v -p codesigning "$kc" | awk -v team="($APPLE_TEAM_ID)" '/"Developer ID Application:/ && index($0,team) {print $2}')
[[ $identity =~ ^[A-F0-9]{40}$ ]]
xcrun notarytool store-credentials release --keychain "$kc" --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD"
unset APPLE_APP_PASSWORD
mkdir -p dist
for app in "$@"; do
    case "$(basename "$app")" in
        "IPv6 DDNS.app") id=com.ipv6ddns.app; exe=IPv6-DDNS;;
        TailRemote.app) id=com.reddawn.tailremote; exe=TailRemote;;
        *) exit 1;;
    esac
    plist="$app/Contents/Info.plist"
    [[ $(plutil -extract CFBundleIdentifier raw "$plist") = "$id" ]]
    [[ $(plutil -extract CFBundleExecutable raw "$plist") = "$exe" ]]
    embedded=0
    if [[ "$id" == com.ipv6ddns.app && ${DDNS_EMBEDDED:-0} == 1 ]]; then
        python3 -I scripts/sign-helpers.py "$app" "$identity" "$kc"
        embedded=1
    fi
    # Nested code is allowed only in the two verified helpers.
    while IFS= read -r -d '' file; do
        if [[ $embedded == 1 && "$file" == "$app/Contents/Helpers/"* ]]; then continue; fi
        if file -b "$file" | grep -q Mach-O; then
            [[ "$file" = "$app/Contents/MacOS/$exe" ]] || exit 1
        fi
    done < <(find "$app" -type f -print0)
    req="identifier \"$id\" and anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"$APPLE_TEAM_ID\""
    sign=(--force --keychain "$kc" --sign "$identity" --options runtime --timestamp)
    codesign "${sign[@]}" --identifier "$id" -r="designated => $req" "$app"
    codesign --verify --deep --strict -R="$req" "$app"
    codesign --verify --strict -R="$req" "$app/Contents/MacOS/$exe"
    codesign -dvv "$app" 2>&1 | grep -Fx "TeamIdentifier=$APPLE_TEAM_ID" >/dev/null
    codesign -dr - "$app" 2>&1 | grep -F "designated =>" | grep -F "$APPLE_TEAM_ID" | grep -F "$id" >/dev/null
    echo "$id verified Developer ID Application, Team ID and designated requirement"
    ditto -c -k --keepParent "$app" "$tmp/$id.zip"
    xcrun notarytool submit "$tmp/$id.zip" --keychain "$kc" --keychain-profile release --wait
    xcrun stapler staple "$app"
    xcrun stapler validate "$app"
    spctl --assess --type execute "$app"
    stage=$(mktemp -d "$tmp/stage.XXXXXX")
    ditto "$app" "$stage/$(basename "$app")"
    ln -s /Applications "$stage/Applications"
    dmg="dist/$(basename "$app" .app).dmg"
    hdiutil create -quiet -ov -format UDZO -fs HFS+ -srcfolder "$stage" "$dmg"
    codesign "${sign[@]}" "$dmg"
    xcrun notarytool submit "$dmg" --keychain "$kc" --keychain-profile release --wait
    xcrun stapler staple "$dmg"
    xcrun stapler validate "$dmg"
    codesign --verify --strict "$dmg"
    codesign -dvv "$dmg" 2>&1 | grep -Fx "TeamIdentifier=$APPLE_TEAM_ID" >/dev/null
    echo "$id app and DMG notarization and stapling verified"
done
