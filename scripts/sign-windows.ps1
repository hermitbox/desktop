# SPDX-License-Identifier: AGPL-3.0-only
# Tauri's signCommand for Windows builds: signs one file with the build's self-signed certificate
# (its thumbprint in HERMITBOX_SIGN_THUMBPRINT). Windows does not trust it; the download page says so.
param([Parameter(Mandatory = $true)][string]$Path)
$ErrorActionPreference = 'Stop'
$cert = Get-Item "Cert:\CurrentUser\My\$env:HERMITBOX_SIGN_THUMBPRINT"
$result = Set-AuthenticodeSignature -FilePath $Path -Certificate $cert -HashAlgorithm SHA256
if (-not $result.SignerCertificate) { throw "signing $Path failed: $($result.StatusMessage)" }
Write-Host "signed $Path ($($result.Status))"
