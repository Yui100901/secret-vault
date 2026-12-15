# Exercise post-signing policy without a private key or an OS trust store.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. "$PSScriptRoot/signature.ps1"
$env:SV_WINDOWS_PUBLISHER = 'CN=Example'
$env:SV_WINDOWS_CERT_SHA256 = 'ab' * 32
$cert = [pscustomobject]@{ Subject = 'CN=Example' }
$cert | Add-Member -MemberType ScriptMethod -Name GetCertHashString -Value {
    if ($args[0] -ne 'SHA256') { throw 'Wrong hash algorithm' }
    'AB' * 32
}
$signed = [pscustomobject]@{
    Status = 'Valid'
    SignatureType = 'Authenticode'
    TimeStamperCertificate = $true
    SignerCertificate = $cert
}
function Assert-Rejected([scriptblock]$Check) {
    try { & $Check } catch { return }
    throw 'A failing signature check was accepted.'
}
Assert-Publisher $signed -Stable
Assert-Publisher ([pscustomobject]@{ Status = 'NotSigned' })
Assert-Rejected { Assert-Publisher $signed }
foreach ($status in 'NotSigned', 'HashMismatch', 'NotTrusted') {
    $signed.Status = $status
    Assert-Rejected { Assert-Publisher $signed -Stable }
}
$signed.Status = 'Valid'
$signed.TimeStamperCertificate = $null
Assert-Rejected { Assert-Publisher $signed -Stable }
$signed.TimeStamperCertificate = $true
$cert.Subject = 'CN=Different'
Assert-Rejected { Assert-Publisher $signed -Stable }
$cert.Subject = 'CN=Example'
$env:SV_WINDOWS_CERT_SHA256 = 'cd' * 32
Assert-Rejected { Assert-Publisher $signed -Stable }
$env:SV_WINDOWS_CERT_SHA256 = ''
Assert-Rejected { Assert-Publisher $signed -Stable }
Write-Host 'PASS Windows test and stable identity checks'

# Simulate the OS provider only. The downloader must still check the actual file
# name and digest even when the same publisher also signed an older build.
& {
    $env:SV_WINDOWS_CERT_SHA256 = 'ab' * 32
    $version = (Get-Content -LiteralPath "$PSScriptRoot/../../src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json).version
    $dir = [IO.Directory]::CreateTempSubdirectory('sv-signature-')
    $file = Join-Path $dir.FullName "Secret-Vault-$version-windows-x64-setup.exe"
    $other = Join-Path $dir.FullName 'other.exe'
    function Get-AuthenticodeSignature([string]$LiteralPath) { $signed }
    try {
        [IO.File]::WriteAllText($file, 'Synthetic fixture')
        Copy-Item -LiteralPath $file -Destination $other
        $env:SV_WINDOWS_SHA256 = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
        & "$PSScriptRoot/verify-release.ps1" -Path $file
        Assert-Rejected { & "$PSScriptRoot/verify-release.ps1" -Path $other }
        $signed.Status = 'NotSigned'
        Assert-Rejected { & "$PSScriptRoot/verify-release.ps1" -Path $file }
        $signed.Status = 'Valid'
        [IO.File]::AppendAllText($file, 'changed')
        Assert-Rejected { & "$PSScriptRoot/verify-release.ps1" -Path $file }
    } finally {
        $dir.Delete($true)
    }
}
Write-Host 'PASS Windows download digest, filename and simulated signature checks'
