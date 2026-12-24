<#!
.SYNOPSIS
  Configure the local Cangjie SDK environment for the OpenIDEA plugin.
.DESCRIPTION
  Mirrors the official <Cangjie SDK>/build-tools/envsetup.ps1:
  1. Add the SDK's bin, tools/bin, tools/lib and runtime library directories to the user PATH,
     so cjpm / LSPServer and their DLLs resolve when OpenIDEA starts.
  2. Set user-level CANGJIE_HOME (pointing to build-tools) for the Cangjie toolchain.
  Both are persistent user environment variables; restart OpenIDEA afterwards.
  On Linux/macOS, source <Cangjie SDK>/build-tools/envsetup.sh instead; no script is
  required if you select the executables in OpenIDEA Settings > Plugins > Choose executable.
.EXAMPLE
  powershell -File tools/openidea-cangjie/setup-env.ps1
  powershell -File tools/openidea-cangjie/setup-env.ps1 -SdkRoot "D:\cangjie\26.0\cangjie"
#>
param(
    [string]$SdkRoot = (Join-Path $env:USERPROFILE ".cangjie-sdk\26.0\cangjie")
)

$ErrorActionPreference = "Stop"

$buildTools = Join-Path $SdkRoot "build-tools"
$binDir = Join-Path $buildTools "tools\bin"
$lspExe = Join-Path $binDir "LSPServer.exe"

if (-not (Test-Path $lspExe)) {
    throw "Cangjie language server not found: $lspExe`nInstall the Cangjie SDK or pass -SdkRoot with the SDK root."
}

$pathEntries = @(
    (Join-Path $buildTools "runtime\lib\windows_x86_64_cjnative"),
    (Join-Path $buildTools "lib\windows_x86_64_cjnative"),
    (Join-Path $buildTools "bin"),
    $binDir,
    (Join-Path $env:USERPROFILE ".cjpm\bin"),
    (Join-Path $buildTools "tools\lib")
)

$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ([string]::IsNullOrEmpty($userPath)) {
    $userPath = ""
}
$parts = @($userPath -split ';' | Where-Object { $_.Trim().Length -gt 0 })
$missing = @($pathEntries | Where-Object { $parts -notcontains $_ })
if ($missing.Count -gt 0) {
    [Environment]::SetEnvironmentVariable("Path", (($missing + $parts) -join ';'), "User")
    Write-Host "Added to user PATH:"
    $missing | ForEach-Object { Write-Host "  $_" }
} else {
    Write-Host "All Cangjie SDK directories are already on user PATH"
}

$cangjieHome = $buildTools
$currentHome = [Environment]::GetEnvironmentVariable("CANGJIE_HOME", "User")
if ($currentHome -ne $cangjieHome) {
    [Environment]::SetEnvironmentVariable("CANGJIE_HOME", $cangjieHome, "User")
    Write-Host "Set CANGJIE_HOME: $cangjieHome"
} else {
    Write-Host "CANGJIE_HOME already: $cangjieHome"
}

Write-Host "`nDone. Restart OpenIDEA for the environment changes to take effect."
