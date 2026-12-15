# Manual, isolated signing step. The signing key stays in the Windows certificate provider.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. "$PSScriptRoot/signature.ps1"

if (!$IsWindows -or $env:SV_SIGNING_APPROVED -cne 'yes' -or
    ($env:CI -and !$env:GITHUB_ACTIONS) -or
    ($env:GITHUB_ACTIONS -and ($env:GITHUB_EVENT_NAME -cne 'workflow_dispatch' -or
        $env:GITHUB_REF -cne 'refs/heads/main' -or $env:GITHUB_REPOSITORY -ine 'Yui100901/secret-vault'))) {
    throw 'Use an approved, isolated release runner.'
}
if ($env:SV_UNSIGNED_SHA256 -notmatch '^[a-fA-F0-9]{64}$' -or
    $env:SV_WINDOWS_CERT_SHA256 -notmatch '^[a-fA-F0-9]{64}$' -or
    [string]::IsNullOrWhiteSpace($env:SV_WINDOWS_PUBLISHER) -or
    $env:SV_WINDOWS_TIMESTAMP -notmatch '^https?://[^\s]+$') {
    throw 'Missing trusted release inputs.'
}
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$version = (Get-Content "$root/src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json).version
$name = "Secret-Vault-$version-windows-x64-setup.exe"
$inputFile = Join-Path $root "artifacts/windows/$version/$name"
$destination = Join-Path $root "artifacts/stable/windows/$version"
if (Test-Path -LiteralPath $destination) { throw 'Stable output already exists.' }
$certificates = @(Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Where-Object {
    $_.HasPrivateKey -and $_.Subject -ceq $env:SV_WINDOWS_PUBLISHER -and
    $_.GetCertHashString('SHA256') -eq $env:SV_WINDOWS_CERT_SHA256
})
if ($certificates.Count -ne 1) { throw 'Expected one approved code signing identity.' }
$stage = Join-Path (Split-Path $destination) ('.sign-' + [guid]::NewGuid())
[void][IO.Directory]::CreateDirectory($stage)
try {
    $setup = Join-Path $stage $name
    Copy-Item -LiteralPath $inputFile -Destination $setup
    if ((Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash -ne $env:SV_UNSIGNED_SHA256) {
        throw 'Installer differs from the approved unsigned build.'
    }
    Assert-Publisher (Get-AuthenticodeSignature -LiteralPath $setup)
    # /sha1 selects the pinned certificate in the store, never the content digest.
    & signtool.exe sign /sha1 $certificates[0].Thumbprint /fd SHA256 /tr $env:SV_WINDOWS_TIMESTAMP /td SHA256 $setup
    if ($LASTEXITCODE -ne 0) { throw 'Signing or timestamping failed.' }
    Assert-Publisher (Get-AuthenticodeSignature -LiteralPath $setup) -Stable
    $hash = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText("$setup.sha256", "$hash  $name" + [char]10, [Text.Encoding]::ASCII)
    [IO.Directory]::Move($stage, $destination)
    Write-Host "Verified $name SHA-256 $hash"
    Write-Host "Publisher $env:SV_WINDOWS_PUBLISHER certificate SHA-256 $env:SV_WINDOWS_CERT_SHA256"
} finally {
    if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
}
