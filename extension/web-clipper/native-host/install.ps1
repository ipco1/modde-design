# Registers fc-clip-host.exe, the native messaging host of the Modde web clipper, with Chrome, Edge, Brave and
# Firefox for the current user (Linux and macOS have install.sh). Run it once, then load the extension in the browser
# (see ..\README.md).
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File install.ps1 [-HostPath <fc-clip-host.exe>] [-Project <folder>]
#                                                                  [-Uninstall]
#
# -HostPath  default: fc-clip-host.exe on PATH, else target\release or target\debug of this checkout.
# -Project   the project folder the clips go to (default: %FRANKENCANVAS_HOME% or Documents\Frankencanvas).
# Only the current user's registry keys and %LOCALAPPDATA%\Modde are written.
param(
    [string]$HostPath = "",
    [string]$Project = "",
    [switch]$Uninstall
)

$ErrorActionPreference = "Stop"

$HostName = "design.modde.clipper"
# The id Chromium browsers give the extension: it comes from the `key` in manifest.json, so it never changes.
$ChromiumExtensionId = "kokdbnfmgkcakcknbmmionpmdbookbec"
$FirefoxExtensionId = "clipper@modde.design"

$Data = Join-Path $env:LOCALAPPDATA "Modde"
# Where each family of browsers looks for the path of the host manifest.
$RegistryKeys = @{
    chromium = @(
        "HKCU:\Software\Google\Chrome\NativeMessagingHosts\$HostName",
        "HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\$HostName",
        "HKCU:\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\$HostName"
    )
    firefox = @("HKCU:\Software\Mozilla\NativeMessagingHosts\$HostName")
}

if ($Uninstall) {
    foreach ($keys in $RegistryKeys.Values) {
        foreach ($key in $keys) {
            if (Test-Path $key) { Remove-Item -Path $key -Force; Write-Host "removed $key" }
        }
    }
    foreach ($name in @("fc-clip-host.cmd", "$HostName.chromium.json", "$HostName.firefox.json")) {
        $file = Join-Path $Data $name
        if (Test-Path $file) { Remove-Item -Path $file -Force; Write-Host "removed $file" }
    }
    return
}

if (-not $HostPath) {
    $Here = Split-Path -Parent $MyInvocation.MyCommand.Path
    $onPath = Get-Command "fc-clip-host.exe" -ErrorAction SilentlyContinue
    $candidates = @(
        $(if ($onPath) { $onPath.Source }),
        (Join-Path $Here "..\..\..\target\release\fc-clip-host.exe"),
        (Join-Path $Here "..\..\..\target\debug\fc-clip-host.exe")
    )
    $HostPath = $candidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
}
if (-not $HostPath -or -not (Test-Path $HostPath)) {
    throw "can't find fc-clip-host.exe. Build it (cargo build --release -p fc-mcp) or pass -HostPath <path>."
}
$HostPath = (Resolve-Path $HostPath).Path

if (-not $Project) {
    $Project = if ($env:FRANKENCANVAS_HOME) { $env:FRANKENCANVAS_HOME } else { Join-Path $env:USERPROFILE "Documents\Frankencanvas" }
}

New-Item -ItemType Directory -Force -Path $Data | Out-Null

# The browser starts the host with no arguments of ours, so a small script adds the project folder.
$Wrapper = Join-Path $Data "fc-clip-host.cmd"
$script = "@echo off`r`n`"$HostPath`" --project `"$Project`" %*`r`n"
[System.IO.File]::WriteAllText($Wrapper, $script, (New-Object System.Text.ASCIIEncoding))

$Description = "Modde web clipper: saves what the extension sends to a board's Unsorted tray"
$Manifests = @{
    chromium = [ordered]@{
        name = $HostName; description = $Description; path = $Wrapper; type = "stdio"
        allowed_origins = @("chrome-extension://$ChromiumExtensionId/")
    }
    firefox = [ordered]@{
        name = $HostName; description = $Description; path = $Wrapper; type = "stdio"
        allowed_extensions = @($FirefoxExtensionId)
    }
}
$NoByteOrderMark = New-Object System.Text.UTF8Encoding $false
foreach ($family in $Manifests.Keys) {
    $file = Join-Path $Data "$HostName.$family.json"
    [System.IO.File]::WriteAllText($file, ($Manifests[$family] | ConvertTo-Json -Depth 4), $NoByteOrderMark)
    foreach ($key in $RegistryKeys[$family]) {
        New-Item -Path $key -Force | Out-Null
        Set-ItemProperty -Path $key -Name "(default)" -Value $file
        Write-Host "registered with $family`: $key"
    }
}
Write-Host "host:    $HostPath"
Write-Host "project: $Project"
Write-Host "Now load the extension (README.md) and click its button."
