# Disposable CI account only. Test installation and all UI operations without admin rights.
param([switch]$Stable)
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or $env:GITHUB_ACTIONS -ne 'true' -or $env:SV_TEST_RUNNER -ne 'github-hosted') {
    throw 'This check requires a disposable GitHub-hosted Windows runner.'
}

$name = 'sv' + [guid]::NewGuid().ToString('N').Substring(0, 12)
$password = ConvertTo-SecureString ('Sv1!' + [Convert]::ToBase64String([Security.Cryptography.RandomNumberGenerator]::GetBytes(32))) -AsPlainText -Force
$credential = [pscredential]::new("$env:COMPUTERNAME\$name", $password)
$stdout = Join-Path $env:RUNNER_TEMP "$name-out.txt"
$stderr = Join-Path $env:RUNNER_TEMP "$name-err.txt"
$user = New-LocalUser -Name $name -Password $password
try {
    $users = Get-LocalGroup -SID 'S-1-5-32-545'
    if ($user.SID -notin (Get-LocalGroupMember -Group $users).SID) {
        Add-LocalGroupMember -Group $users -Member $user
    }
    $mode = if ($Stable) { " -Stable" } else { "" }
    $test = Start-Process -FilePath "$PSHOME\pwsh.exe" -Credential $credential -LoadUserProfile `
        -WorkingDirectory (Get-Location).Path -ArgumentList "-NoProfile -NonInteractive -File `"$PSScriptRoot\smoke.ps1`"$mode" `
        -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru -Wait
    Get-Content -LiteralPath $stdout, $stderr
    if ($test.ExitCode -ne 0) { throw "Windows installer checks failed with exit code $($test.ExitCode)" }
} finally {
    Remove-LocalUser -SID $user.SID
    $password.Dispose()
}
