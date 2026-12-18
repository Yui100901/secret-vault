# Only run on a fresh, disposable GitHub-hosted Windows runner. Never touch a personal vault.
param([switch]$Stable)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/signature.ps1"
Set-StrictMode -Version Latest
if (!$IsWindows -or $env:GITHUB_ACTIONS -ne 'true' -or $env:SV_TEST_RUNNER -ne 'github-hosted') {
    throw 'Installer smoke tests require a disposable GitHub-hosted Windows runner.'
}
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = [Security.Principal.WindowsPrincipal]::new($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator) -or
    $identity.Name.Split('\')[-1] -notmatch '^sv[a-f0-9]{12}$') {
    throw 'Expected the disposable standard user.'
}
# Known folders can expand the runner's inherited USERPROFILE. Resolve the actual
# profile loaded by Windows from the standard user's SID before starting any child.
$env:USERNAME = $identity.Name.Split('\')[-1]
$profileKey = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$($identity.User.Value)"
$env:USERPROFILE = Get-ItemPropertyValue -LiteralPath $profileKey -Name ProfileImagePath
if ((Split-Path $env:USERPROFILE -Leaf) -notlike "$env:USERNAME*" -or
    !(Test-Path $env:USERPROFILE -PathType Container)) { throw 'Unexpected user profile for the test SID' }
$env:HOMEDRIVE = Split-Path $env:USERPROFILE -Qualifier
$env:HOMEPATH = Split-Path $env:USERPROFILE -NoQualifier
$env:LOCALAPPDATA = Join-Path $env:USERPROFILE 'AppData\Local'
$env:APPDATA = Join-Path $env:USERPROFILE 'AppData\Roaming'
$env:TMP = $env:TEMP = Join-Path $env:LOCALAPPDATA 'Temp'
[void][IO.Directory]::CreateDirectory($env:TEMP)
Write-Host 'PASS Fresh Windows profile without administrator rights'
Set-Location (Resolve-Path "$PSScriptRoot/../..")
$config = Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json
$version = $config.version
$channel = if ($Stable) { 'artifacts/stable' } else { 'artifacts' }
$setup = (Resolve-Path "$channel/windows/$version/Secret-Vault-$version-windows-x64-setup.exe").Path
$baseline = (Resolve-Path 'src-tauri/target/installer-test/baseline.exe').Path
$folder = Join-Path $env:LOCALAPPDATA 'Secret Vault'
$exe = Join-Path $folder 'secret-vault.exe'
$uninstaller = Join-Path $folder 'uninstall.exe'
$appData = Join-Path $env:LOCALAPPDATA $config.identifier
$database = Join-Path $appData 'vault.sqlite3'
$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Secret Vault'
if ((Test-Path $folder) -or (Test-Path $appData) -or (Test-Path $uninstallKey)) {
    throw 'This test requires an unused account without a previous Secret Vault installation.'
}

function Assert-Check([bool]$Passed, [string]$Description) {
    if (!$Passed) { throw $Description }
    Write-Host "PASS $Description"
}
function Get-Digest([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}
function Invoke-Setup([string]$Installer, [switch]$ExpectRejection) {
    # Keep the test harness on the parent PATH, but no developer tools on the installer PATH.
    $originalPath = $env:PATH
    try {
        $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
        if (Get-Command node.exe, cargo.exe, rustc.exe -ErrorAction SilentlyContinue) {
            throw 'Developer tools were found on the installer PATH.'
        }
        $process = Start-Process -FilePath $Installer -ArgumentList '/S' -PassThru -Wait
    } finally { $env:PATH = $originalPath }
    if ($ExpectRejection) {
        Assert-Check ($process.ExitCode -ne 0) 'Older installer rejected the downgrade'
    } elseif ($process.ExitCode -ne 0) { throw "Installer returned $($process.ExitCode)" }
}
function Install-Package([string]$Installer, [string]$ExpectedVersion) {
    Invoke-Setup $Installer
    $metadata = Get-ItemProperty -LiteralPath $uninstallKey
    Assert-Check ($metadata.DisplayVersion -eq $ExpectedVersion) "HKCU version $ExpectedVersion"
    Assert-Check (($metadata.InstallLocation.Trim('"') -eq $folder) -and (Test-Path $exe) -and (Test-Path $uninstaller)) 'Current-user installation and uninstaller'
    $stream = [System.IO.File]::OpenRead($exe)
    try {
        $reader = [IO.BinaryReader]::new($stream)
        $stream.Position = 0x3c
        $stream.Position = $reader.ReadInt32() + 4
        Assert-Check ($reader.ReadUInt16() -eq 0x8664) 'Installed executable is x64'
    } finally { $stream.Dispose() }
}
function Uninstall-Package {
    Invoke-Setup $uninstaller
    $deadline = [datetime]::UtcNow.AddSeconds(30)
    while (((Test-Path $exe) -or (Test-Path $uninstaller) -or (Test-Path $uninstallKey)) -and [datetime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 300
    }
    Assert-Check (!(Test-Path $exe) -and !(Test-Path $uninstaller) -and !(Test-Path $uninstallKey)) 'Removed application and HKCU uninstall entry'
}
function Test-InstalledApp([string]$Phase) {
    node scripts/windows/ui-smoke.mjs $exe $Phase $scratch
    if ($LASTEXITCODE -ne 0) { throw "Installed app test failed in phase $Phase" }
}

$hashLine = (Get-Content -LiteralPath "$setup.sha256" -Raw).TrimEnd()
Assert-Check ($hashLine -ceq "$(Get-Digest $setup)  $(Split-Path $setup -Leaf)") 'Installer SHA-256 and filename'
if ($Stable) {
    & "$PSScriptRoot/verify-release.ps1" -Path $setup
} else {
    Assert-Publisher (Get-AuthenticodeSignature -LiteralPath $setup)
}
Write-Host "PASS Installer signature policy (stable = $Stable)"
$scratch = (New-Item -ItemType Directory -Path (Join-Path $env:TEMP ("vault-" + [guid]::NewGuid()))).FullName

Install-Package $baseline '0.0.0'
$oldBinary = Get-Digest $exe
Test-InstalledApp create
$before = Get-Digest $database
Install-Package $setup $version
# Tauri patches the packaged executable with NSIS metadata and then restores the
# raw Cargo output. Compare actual installed files across upgrade and clean install.
$upgradedBinary = Get-Digest $exe
Assert-Check ($upgradedBinary -ne $oldBinary) 'Upgrade replaced the baseline executable'
Assert-Check ((Get-Digest $database) -eq $before) 'Upgrade preserved the database byte for byte'
Invoke-Setup $baseline -ExpectRejection
Assert-Check (((Get-ItemProperty -LiteralPath $uninstallKey).DisplayVersion -eq $version) -and
    ((Get-Digest $exe) -eq $upgradedBinary) -and ((Get-Digest $database) -eq $before)) 'Downgrade left app and database intact'
Test-InstalledApp upgrade
$before = Get-Digest $database
# On this disposable profile, a noninteractive switch must not bypass the
# local vault warning. The NSIS launcher can exit before its child uninstaller.
Start-Process -FilePath $uninstaller -ArgumentList '/S', '/DELETEAPPDATA' -WindowStyle Hidden -Wait
Assert-Check ((Test-Path $uninstallKey) -and (Test-Path $uninstaller) -and
    ((Get-Digest $exe) -eq $upgradedBinary) -and ((Get-Digest $database) -eq $before)) 'Silent deletion refused before removing app or vault'
Uninstall-Package
Assert-Check ((Get-Digest $database) -eq $before) 'Default uninstall preserved the database byte for byte'
if (!$Stable) {
    $zip = $setup.Replace('-setup.exe', '-portable.zip')
    $hashLine = (Get-Content -LiteralPath "$zip.sha256" -Raw).TrimEnd()
    Assert-Check ($hashLine -ceq "$(Get-Digest $zip)  $(Split-Path $zip -Leaf)") 'Portable ZIP SHA-256 and filename'
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        Assert-Check ($archive.Entries.Count -eq 1 -and $archive.Entries[0].FullName -ceq 'secret-vault.exe') 'ZIP contains only the application'
    } finally {
        $archive.Dispose()
    }
    $directory = Join-Path $scratch '免安装 Portable'
    Expand-Archive -LiteralPath $zip -DestinationPath $directory
    $portable = Join-Path $directory 'secret-vault.exe'
    Assert-Check ((Get-Digest $portable) -eq $upgradedBinary) 'Portable executable matches installed application'
    node scripts/windows/ui-smoke.mjs $portable portable $scratch
    if ($LASTEXITCODE -ne 0) { throw 'Portable application could not open the existing vault' }
    Assert-Check (!(Test-Path $uninstallKey) -and !(Test-Path $folder) -and
        @(Get-ChildItem -LiteralPath $directory -Force).Count -eq 1) 'Portable run required no installation or adjacent vault'
    $before = Get-Digest $database
}
Install-Package $setup $version
Assert-Check ((Get-Digest $exe) -eq $upgradedBinary) 'Fresh installation matches the upgraded executable'
Assert-Check ((Get-Digest $database) -eq $before) 'Reinstall preserved the database byte for byte'
Test-InstalledApp reinstall
Test-InstalledApp transfer

# The app has exited. Move only the test fixture to simulate a new device.
Move-Item -LiteralPath $appData -Destination (Join-Path $scratch 'original-vault')
Test-InstalledApp restore
Uninstall-Package
