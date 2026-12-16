# macOS certificate UI regression (1609)

Run from the repository on macOS with dependencies cached.

```sh
mkdir -p target/1609/tmp
export TMPDIR="$PWD/target/1609/tmp" DDNS_UI_EVIDENCE="$PWD/target/1609"
cargo run --offline --locked --features ui-regression -- --ui-regression
cargo test --offline --locked
```

The test opens the native window with a synthetic host.example.test snapshot and a /dev/null lock. It clicks the settings toggle through AppKit, dispatches the Cloudflare and Aliyun selections, checks the HTTPS state and certificate button bindings, then collapses the window. Inspect compact.png, cloudflare.png and aliyun.png in the evidence directory.

The test skips normal tray startup, polling and daemon access. It does not click the export dialogs, issue a live certificate or verify installation. Release builds omit the regression entry point.

## Windows 2026121609

Use an interactive Windows session to run the Win32 window against a synthetic
service response. From Windows PowerShell with the x64 GNU toolchain:

```powershell
cargo test --locked --target x86_64-pc-windows-gnu
cargo build --locked --target x86_64-pc-windows-gnu --features ui-regression
$p = Start-Process .\target\x86_64-pc-windows-gnu\debug\ipv6-ddns.exe -ArgumentList '--ui-regression' -PassThru -Wait
if ($p.ExitCode -ne 0) { throw "Windows UI regression failed ($($p.ExitCode))" }
```

The window uses the regular certificate and DDNS controls with a simulated
`host.example.test` response. The test checks the old backend upgrade prompt,
Cloudflare and Aliyun fields, IPv6 suffix, saved and draft HTTPS states, the
three export bindings, and the resulting Save request. It skips live dialogs,
tray startup, and SCM access. The unit suite separately checks restricted
named-pipe replies, fake ACME issue/renewal, and creation of a non-overwriting
export file on a local Windows volume. The installer uses the standard release
binary without the regression feature.
