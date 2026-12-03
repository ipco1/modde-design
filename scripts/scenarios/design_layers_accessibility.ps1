param(
    [Parameter(Mandatory = $true)][string]$Workspace,
    [Parameter(Mandatory = $true)][long]$Board,
    [Parameter(Mandatory = $true)][string]$Artwork,
    [Parameter(Mandatory = $true)][string]$Layer
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$workspacePath = (Resolve-Path -LiteralPath $Workspace).Path
$executable = (Resolve-Path -LiteralPath $env:FC_APP).Path
$python = @'
import sys
from pathlib import Path

sys.path.insert(0, str(Path(sys.argv[1]).parent))
from mcp_session import Session

with Session(sys.argv[2]) as session:
    board = int(sys.argv[3])
    layer_path = f"{sys.argv[4]}/{sys.argv[5]}"
    node, = session.call("design_read", {
        "board": board, "path": layer_path, "depth": 0, "problems": False,
    })["nodes"]
    expected = node["id"]
    actual = session.call("app_status", {})
    assert actual["current_board"] == board and actual["selection"] == [expected], actual
    print(f"UI Automation invoked layer {expected}; app_status confirms the exact selection.")
'@

function Find-AccessibleControl($window, [string]$name) {
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::NameProperty, $name)
    return $window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}

$scratch = Join-Path $env:TEMP ('modde-uia-' + [Guid]::NewGuid().ToString('N'))
[void][System.IO.Directory]::CreateDirectory($scratch)
$oldConfig = $env:XDG_CONFIG_HOME
$env:XDG_CONFIG_HOME = Join-Path $scratch 'config'
$process = $null
try {
    $process = Start-Process -FilePath $executable -ArgumentList @("`"$workspacePath`"", '--board', "$Board") -PassThru
    $deadline = [DateTime]::UtcNow.AddSeconds(25)
    $control = $null
    do {
        Start-Sleep -Milliseconds 250
        $process.Refresh()
        if ($process.HasExited) { throw "The isolated Modde app exited: $($process.ExitCode)" }
        if ($process.MainWindowHandle -eq [IntPtr]::Zero) { continue }
        $window = [System.Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
        $control = Find-AccessibleControl $window "$Layer, Frame"
    } until ($null -ne $control -or [DateTime]::UtcNow -gt $deadline)
    if ($null -eq $control -or
        $null -eq (Find-AccessibleControl $window "$Artwork, Frame") -or
        $null -eq (Find-AccessibleControl $window "Collapse $Artwork")) {
        throw 'UI Automation did not expose both named layers and the artboard disclosure button.'
    }
    $pattern = $null
    if ($control.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$pattern)) {
        $pattern.Invoke()
    } elseif ($control.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$pattern)) {
        $pattern.Select()
    } else {
        $patterns = $control.GetSupportedPatterns() | ForEach-Object ProgrammaticName
        throw "The layer supports neither Invoke nor Select. Available patterns: $($patterns -join ', ')."
    }
    Start-Sleep -Milliseconds 300
    $python | python -X utf8 - $PSCommandPath $workspacePath $Board $Artwork $Layer
    if ($LASTEXITCODE -ne 0) { throw 'The live MCP selection check failed.' }
} finally {
    $env:XDG_CONFIG_HOME = $oldConfig
    if ($process -and -not $process.HasExited) {
        if (-not $process.CloseMainWindow() -or -not $process.WaitForExit(5000)) {
            Stop-Process -Id $process.Id
            $process.WaitForExit()
        }
    }
    if (Test-Path -LiteralPath $scratch) { Remove-Item -LiteralPath $scratch -Recurse }
}
