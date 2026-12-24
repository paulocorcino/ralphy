# Throwaway DPAPI measurement for the at-rest secret spike. Not product code.
# usage: pwsh -File dpapi.ps1 protect|unprotect|unprotect-wrong-entropy|header <dir>
param([string]$Op, [string]$Dir)
$ErrorActionPreference = 'Stop'
$blobPath = Join-Path $Dir 'secret.dpapi'
$entropy = [Text.Encoding]::UTF8.GetBytes('ralphy/vault-identity')
$log = Join-Path $Dir 'log.txt'
function Write-Line([string]$text) {
    $line = "$(Get-Date -Format HH:mm:ss) [$env:USERNAME pid=$PID] $Op $text"
    Add-Content -Path $log -Value $line
    $line
}
try {
    switch ($Op) {
        'protect' {
            $plain = [Text.Encoding]::UTF8.GetBytes('secret-value')
            $blob = [Security.Cryptography.ProtectedData]::Protect($plain, $entropy, 'CurrentUser')
            [IO.File]::WriteAllBytes($blobPath, $blob)
            Write-Line "ok, $($blob.Length) bytes"
        }
        'unprotect' {
            $blob = [IO.File]::ReadAllBytes($blobPath)
            $plain = [Security.Cryptography.ProtectedData]::Unprotect($blob, $entropy, 'CurrentUser')
            Write-Line "ok: $([Text.Encoding]::UTF8.GetString($plain))"
        }
        'unprotect-wrong-entropy' {
            $blob = [IO.File]::ReadAllBytes($blobPath)
            $null = [Security.Cryptography.ProtectedData]::Unprotect($blob, [byte[]](1, 2), 'CurrentUser')
            Write-Line 'ok (unexpected)'
        }
        'header' {
            $blob = [IO.File]::ReadAllBytes($blobPath)
            $guid = [Guid]::new([byte[]]$blob[24..39])
            Write-Line "master key guid in blob: $guid"
        }
    }
} catch {
    Write-Line "FAILED: $($_.Exception.InnerException.Message ?? $_.Exception.Message)"
}
