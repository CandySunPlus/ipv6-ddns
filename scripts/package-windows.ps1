[CmdletBinding()]
param(
    [string]$Binary = 'target/x86_64-pc-windows-gnu/release/ipv6-ddns.exe',
    [string]$Compiler = 'ISCC.exe'
)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $Binary = (Resolve-Path -LiteralPath $Binary).ProviderPath
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($Binary))
    try {
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw 'Expected a Windows executable' }
        $reader.BaseStream.Position = 0x3C
        $reader.BaseStream.Position = $reader.ReadUInt32()
        if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) {
            throw 'Expected a Windows x64 executable'
        }
    } finally {
        $reader.Dispose()
    }
    & $Compiler "/DBinary=$Binary" (Join-Path $PSScriptRoot 'windows.iss')
    if ($LASTEXITCODE -ne 0) { throw "Inno Setup compiler failed ($LASTEXITCODE)" }
} finally {
    Pop-Location
}
