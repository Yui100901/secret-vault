# Both the signing runner and the disposable standard user verify the same policy.
function Assert-Publisher($Signature, [switch]$Stable) {
    if (!$Stable) {
        if ($Signature.Status -ne 'NotSigned') { throw 'Expected an unsigned Windows executable.' }
        return
    }
    if ($env:SV_WINDOWS_CERT_SHA256 -notmatch '^[a-fA-F0-9]{64}$' -or
        [string]::IsNullOrWhiteSpace($env:SV_WINDOWS_PUBLISHER)) {
        throw 'Set the approved publisher subject and certificate SHA-256.'
    }
    if ($Signature.Status -ne 'Valid' -or $Signature.SignatureType -ne 'Authenticode' -or
        !$Signature.TimeStamperCertificate -or !$Signature.SignerCertificate -or
        $Signature.SignerCertificate.Subject -cne $env:SV_WINDOWS_PUBLISHER -or
        $Signature.SignerCertificate.GetCertHashString('SHA256') -ne $env:SV_WINDOWS_CERT_SHA256) {
        throw 'Missing or invalid Authenticode signature, timestamp or publisher.'
    }
}
