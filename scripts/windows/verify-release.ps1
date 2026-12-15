# Download verification only. Do not install or run the supplied executable.
param([Parameter(Mandatory)][string]$Path)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. "$PSScriptRoot/signature.ps1"
$version = (Get-Content -LiteralPath "$PSScriptRoot/../../src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json).version
$file = Get-Item -LiteralPath $Path
if ($file -isnot [IO.FileInfo] -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
    $file.Name -cne "Secret-Vault-$version-windows-x64-setup.exe" -or $file.Length -eq 0) {
    throw 'Expected a regular Windows x64 installer matching the reviewed checkout.'
}
$hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
if ($hash -ne $env:SV_WINDOWS_SHA256) { throw 'Installer does not match the reviewed signed digest.' }
Assert-Publisher (Get-AuthenticodeSignature -LiteralPath $file.FullName) -Stable
Write-Host "PASS $($file.Name) SHA-256 $hash"
Write-Host "Publisher $env:SV_WINDOWS_PUBLISHER certificate SHA-256 $env:SV_WINDOWS_CERT_SHA256"
