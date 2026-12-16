# Public Windows distribution. Use hashes from the reviewed build, never from
# the untrusted download directory. Neither application is started here.
param(
    [Parameter(Mandatory)][string]$Directory,
    [Parameter(Mandatory)][ValidatePattern('^[a-fA-F0-9]{64}$')][string]$InstallerSha256,
    [Parameter(Mandatory)][ValidatePattern('^[a-fA-F0-9]{64}$')][string]$PortableSha256
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. "$PSScriptRoot/signature.ps1"
$version = (Get-Content -LiteralPath "$PSScriptRoot/../../src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json).version
function Get-VerifiedPackage([string]$Suffix, [string]$Hash) {
    $name = "Secret-Vault-$version-windows-x64-$Suffix"
    $file = Get-Item -LiteralPath (Join-Path $Directory $name)
    if ($file -isnot [IO.FileInfo] -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        $file.Name -cne $name -or !$file.Length -or
        (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash -ne $Hash) {
        throw "Unexpected Windows package or digest for $name"
    }
    return $file.FullName
}
$setup = Get-VerifiedPackage 'setup.exe' $InstallerSha256
$zip = Get-VerifiedPackage 'portable.zip' $PortableSha256
Assert-Publisher (Get-AuthenticodeSignature -LiteralPath $setup)
$archive = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    if ($archive.Entries.Count -ne 1 -or $archive.Entries[0].FullName -cne 'secret-vault.exe' -or
        $archive.Entries[0].Length -le 0) {
        throw 'Expected just secret-vault.exe in the ZIP.'
    }
    $dir = [IO.Directory]::CreateTempSubdirectory('sv-verify-')
    $exe = Join-Path $dir.FullName 'secret-vault.exe'
    try {
        [IO.Compression.ZipFileExtensions]::ExtractToFile($archive.Entries[0], $exe)
        Assert-Publisher (Get-AuthenticodeSignature -LiteralPath $exe)
    } finally {
        [IO.File]::Delete($exe)
        $dir.Delete()
    }
} finally {
    $archive.Dispose()
}
Write-Host "PASS Windows x64 $version installer and portable ZIP match reviewed digests, both executables unsigned"
