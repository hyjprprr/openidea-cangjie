<#!
.SYNOPSIS
  Configure the local Cangjie SDK environment for the OpenIDEA plugin.
.DESCRIPTION
  1. Add <Cangjie SDK>/build-tools/tools/bin to the user PATH so LSPServer.exe resolves.
  2. Set user-level CANGJIE_HOME (pointing to build-tools) for the Cangjie toolchain.
  Both are persistent user environment variables; restart OpenIDEA afterwards.
.EXAMPLE
  powershell -File tools/openidea-cangjie/setup-env.ps1
  powershell -File tools/openidea-cangjie/setup-env.ps1 -SdkRoot "D:\cangjie\26.0\cangjie"
#>
param(
    [string]$SdkRoot = (Join-Path $env:USERPROFILE ".cangjie-sdk\26.0\cangjie")
)

$ErrorActionPreference = "Stop"

$binDir = Join-Path $SdkRoot "build-tools\tools\bin"
$lspExe = Join-Path $binDir "LSPServer.exe"

if (-not (Test-Path $lspExe)) {
    throw "Cangjie language server not found: $lspExe`nInstall the Cangjie SDK or pass -SdkRoot with the SDK root."
}

$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ([string]::IsNullOrEmpty($userPath)) {
    $userPath = ""
}
$parts = $userPath -split ';' | Where-Object { $_.Trim().Length -gt 0 }
if (-not ($parts -contains $binDir)) {
    $newPath = ((@($binDir) + $parts) -join ';')
    [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
    Write-Host "Added to user PATH: $binDir"
} else {
    Write-Host "Already on user PATH: $binDir"
}

$cangjieHome = Join-Path $SdkRoot "build-tools"
$currentHome = [Environment]::GetEnvironmentVariable("CANGJIE_HOME", "User")
if ($currentHome -ne $cangjieHome) {
    [Environment]::SetEnvironmentVariable("CANGJIE_HOME", $cangjieHome, "User")
    Write-Host "Set CANGJIE_HOME: $cangjieHome"
} else {
    Write-Host "CANGJIE_HOME already: $cangjieHome"
}

Write-Host "`nDone. Restart OpenIDEA for the environment changes to take effect."
