<#
.SYNOPSIS
  End-to-end smoke test of a Dynamic Notch setup.exe: install, run, CLI,
  optional upgrade from an older setup, uninstall.

.DESCRIPTION
  Runs in CI (see .github/workflows/ci.yml). It installs into the current
  user's profile, closes any running notch, deletes %APPDATA%\DynamicNotch and
  uninstalls at the end, so it refuses to run outside CI unless -Force is given.

  What it checks:
  - silent install puts the exe in place and registers the right version
  - with -OldSetup: installing over a running older version closes it, updates
    it in place, starts it again, and the short setup wizard opens once
  - a fresh start (no config) creates config.toml and opens the setup wizard
  - CLI commands reach the running notch (settings, setup, expand, notify,
    timer, update) and it keeps running
  - the update check runs and logs its result
  - no panic or fatal error in notch.log
  - `quit` ends the process
  - silent uninstall removes the program and its "Start with Windows" entry,
    keeps %APPDATA%\DynamicNotch and keeps saved API keys

.EXAMPLE
  ./scripts/smoke-test.ps1 -Setup dist/dynamic-notch-v0.3.0-windows-setup.exe -ExpectVersion 0.3.0 -OldSetup old/dynamic-notch-v0.2.0-windows-setup.exe
#>
param(
    [Parameter(Mandatory)] [string] $Setup,
    [Parameter(Mandatory)] [string] $ExpectVersion,
    [string] $OldSetup,
    [switch] $Force
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if (-not $env:CI -and -not $Force) {
    throw "This test installs and uninstalls Dynamic Notch for the current user and deletes its settings. Run it in CI, or pass -Force on a throwaway machine."
}

# Settings files are written with [IO.File] below: no BOM, which the app's
# TOML and JSON readers would reject.
$Setup = (Resolve-Path $Setup).Path
if ($OldSetup) { $OldSetup = (Resolve-Path $OldSetup).Path }

$InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\Dynamic Notch'
$Exe = Join-Path $InstallDir 'dynamic-notch.exe'
$Data = Join-Path $env:APPDATA 'DynamicNotch'
$Log = Join-Path $Data 'notch.log'
$UninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{015FB9B0-067B-4DE0-B6DC-68FDA44B92B6}_is1'
$RunKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$TestCred = 'DynamicNotch/GROQ_API_KEY'

Add-Type -Namespace Smoke -Name Win -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern System.IntPtr FindWindowW(string cls, string title);
[DllImport("user32.dll")]
public static extern bool IsWindowVisible(System.IntPtr hwnd);
'@

$script:Failures = [System.Collections.Generic.List[string]]::new()
function Pass([string] $what) { Write-Host "  ok    $what" -ForegroundColor Green }
function Fail([string] $what) { Write-Host "  FAIL  $what" -ForegroundColor Red; $script:Failures.Add($what) }
function Check([string] $what, [bool] $ok) { if ($ok) { Pass $what } else { Fail $what } }
function Step([string] $name) { Write-Host "`n== $name" -ForegroundColor Cyan }

# Poll $cond every 250 ms for up to $seconds; true once it holds.
function Wait-Until([scriptblock] $cond, [int] $seconds = 20) {
    $end = (Get-Date).AddSeconds($seconds)
    do {
        if (& $cond) { return $true }
        Start-Sleep -Milliseconds 250
    } while ((Get-Date) -lt $end)
    return [bool](& $cond)
}

# [NullString]::Value, not $null: PowerShell passes $null to a string parameter
# as "", and FindWindow would then only match windows with an empty title.
function Test-Window([string] $cls) {
    $h = [Smoke.Win]::FindWindowW($cls, [NullString]::Value)
    return $h -ne [IntPtr]::Zero
}
function Test-Notch { Test-Window 'DynamicNotch.Window' }
function Test-Panel {
    $h = [Smoke.Win]::FindWindowW('DynamicNotch.Panel', [NullString]::Value)
    return $h -ne [IntPtr]::Zero -and [Smoke.Win]::IsWindowVisible($h)
}
function Get-NotchProcess { Get-Process dynamic-notch -ErrorAction SilentlyContinue }
function Read-Log { if (Test-Path $Log) { Get-Content $Log -Raw } else { '' } }

# Start a process and wait for it alone (Start-Process -Wait would also wait
# for anything it starts, such as the notch an update restarts). Returns the
# exit code, or -1 after killing it on timeout.
function Invoke-Timed([string] $file, [string[]] $arguments, [int] $seconds) {
    $p = Start-Process $file -ArgumentList $arguments -PassThru
    if (-not $p.WaitForExit($seconds * 1000)) {
        Write-Host "  timeout: $(Split-Path $file -Leaf) $($arguments -join ' ') still running after $seconds s, killed"
        $p | Stop-Process -Force -ErrorAction SilentlyContinue
        return -1
    }
    return $p.ExitCode
}

# Run the installed exe with arguments; it hands them to the running notch.
function Invoke-Notch([string[]] $arguments) { Invoke-Timed $Exe $arguments 10 }

function Install([string] $file) {
    Invoke-Timed $file @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER') 120
}

# unins000.exe starts a copy of itself from %TEMP% (_iu*.tmp) and exits at
# once; the copy does the work, its [Code] steps last. Wait for it too.
function Uninstall {
    $u = Join-Path $InstallDir 'unins000.exe'
    [void](Invoke-Timed $u @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART') 120)
    if (-not (Wait-Until { -not (Get-Process -Name '_iu*' -ErrorAction SilentlyContinue) } 120)) {
        Write-Host '  timeout: the uninstaller is still running after 120 s'
    }
}

# What the notch and this machine look like when the notch will not show.
function Show-Diagnostics {
    Write-Host "`n--- diagnostics" -ForegroundColor DarkGray
    Write-Host "session: $([Diagnostics.Process]::GetCurrentProcess().SessionId), interactive: $([Environment]::UserInteractive)"
    Write-Host "dwm running: $([bool](Get-Process dwm -ErrorAction SilentlyContinue))"
    Get-NotchProcess | ForEach-Object { Write-Host "notch pid $($_.Id), window title: '$($_.MainWindowTitle)', responding: $($_.Responding)" }
    Show-Log
}

# A check the rest depends on: stop here, with diagnostics, if it fails.
function Require([string] $what, [bool] $ok) {
    Check $what $ok
    if (-not $ok) {
        Show-Diagnostics
        Get-NotchProcess | Stop-Process -Force -ErrorAction SilentlyContinue
        Write-Host "`nStopped: '$what' is needed for the remaining checks." -ForegroundColor Red
        exit 1
    }
}

function Stop-Notch {
    if (Test-Notch) { [void](Invoke-Notch @('quit')) }
    if (-not (Wait-Until { -not (Get-NotchProcess) } 10)) {
        Get-NotchProcess | Stop-Process -Force
        return $false
    }
    return $true
}

function Show-Log {
    Write-Host "`n--- notch.log" -ForegroundColor DarkGray
    Write-Host (Read-Log)
}

# ---------------------------------------------------------------------------

Step 'Clean start'
Get-NotchProcess | Stop-Process -Force -ErrorAction SilentlyContinue
if (Test-Path (Join-Path $InstallDir 'unins000.exe')) {
    Uninstall
    [void](Wait-Until { -not (Test-Path $Exe) } 30)
}
Remove-Item $Data -Recurse -Force -ErrorAction SilentlyContinue
cmdkey "/delete:$TestCred" *> $null
Check 'no install, no settings' (-not (Test-Path $Exe) -and -not (Test-Path $Data))

if ($OldSetup) {
    Step "Install the old version ($(Split-Path $OldSetup -Leaf))"
    Check 'old setup exits with 0' ((Install $OldSetup) -eq 0)
    Check 'old exe installed' (Test-Path $Exe)
    $oldVersion = (Get-ItemProperty $UninstallKey -ErrorAction SilentlyContinue).DisplayVersion
    Write-Host "  old version: $oldVersion"
    Start-Process $Exe
    Require 'old notch window appears' (Wait-Until { Test-Notch } 20)
    Check 'old version wrote config.toml' (Wait-Until { Test-Path (Join-Path $Data 'config.toml') } 10)
    $oldPid = (Get-NotchProcess | Select-Object -First 1).Id

    Step 'Upgrade over the running old version'
    Check 'new setup exits with 0' ((Install $Setup) -eq 0)
    Check "registered version is $ExpectVersion" ((Get-ItemProperty $UninstallKey).DisplayVersion -eq $ExpectVersion)
    Check 'old process was closed' (Wait-Until { -not (Get-Process -Id $oldPid -ErrorAction SilentlyContinue) } 15)
    Require 'notch restarted after the update' (Wait-Until { Test-Notch } 20)
    $proc = Get-NotchProcess | Select-Object -First 1
    Check 'running exe is the installed one' ($proc -and $proc.Path -eq $Exe)
    # No AI or dictation key on this machine: the short wizard is due once.
    Check 'short setup wizard opens once after the update' (Wait-Until { Test-Panel } 15)
    Check 'log has no panic after the update' ((Read-Log) -notmatch 'PANIC|fatal:')
    Check 'quit ends the upgraded notch' (Stop-Notch)

    Step 'Wizard is not shown again after being dismissed'
    # The wizard was closed by quitting, not finished: it may come back. Mark
    # it as skipped the way "Not now" does, then restart.
    [IO.File]::WriteAllText((Join-Path $Data 'state.json'), '{ "setup_version": 1, "setup_skipped": true }')
    Start-Process $Exe
    Require 'notch starts' (Wait-Until { Test-Notch } 20)
    Start-Sleep -Seconds 3
    Check 'no wizard once skipped' (-not (Test-Panel))
    Check 'quit' (Stop-Notch)
    Remove-Item $Data -Recurse -Force
}
else {
    Step 'Install'
    Check 'setup exits with 0' ((Install $Setup) -eq 0)
    Check "registered version is $ExpectVersion" ((Get-ItemProperty $UninstallKey).DisplayVersion -eq $ExpectVersion)
}

Step 'Installed files'
Check 'exe installed' (Test-Path $Exe)
foreach ($f in 'README.md', 'CHANGELOG.md', 'LICENSE.txt', '.env.example', 'dynamic-notch.ico', 'unins000.exe') {
    Check "$f installed" (Test-Path (Join-Path $InstallDir $f))
}
$machine = (Get-CimInstance Win32_Processor | Select-Object -First 1).Architecture  # 12 = ARM64
$peMachine = & {
    $b = [IO.File]::ReadAllBytes($Exe)
    $pe = [BitConverter]::ToInt32($b, 0x3C)
    [BitConverter]::ToUInt16($b, $pe + 4)
}
$wantPe = if ($machine -eq 12) { 0xAA64 } else { 0x8664 }
Check ("exe matches this CPU (PE machine 0x{0:X4})" -f $peMachine) ($peMachine -eq $wantPe)

Step 'First start'
Start-Process $Exe
Require 'notch window appears' (Wait-Until { Test-Notch } 20)
Check 'config.toml created' (Wait-Until { Test-Path (Join-Path $Data 'config.toml') } 10)
Check 'setup wizard opens on first start' (Wait-Until { Test-Panel } 15)

Step 'Command line'
$cmds = @(
    @{ args = @('settings', 'about'); log = 'ipc: settings \["about"\]' },
    @{ args = @('settings', 'modules'); log = 'ipc: settings \["modules"\]' },
    @{ args = @('setup'); log = 'ipc: setup' },
    @{ args = @('expand', 'timer'); log = 'ipc: expand \["timer"\]' },
    @{ args = @('notify', 'Smoke test', 'hello'); log = 'ipc: notify' },
    @{ args = @('timer', '1'); log = 'ipc: timer \["1"\]' },
    @{ args = @('timer', '0'); log = 'ipc: timer \["0"\]' },
    @{ args = @('collapse'); log = 'ipc: collapse' },
    @{ args = @('reload'); log = 'ipc: reload' },
    @{ args = @('update'); log = 'ipc: update' }
)
foreach ($c in $cmds) {
    $name = "dynamic-notch $($c.args -join ' ')"
    $code = Invoke-Notch $c.args
    Check "$name is forwarded" ($code -eq 0 -and (Wait-Until { (Read-Log) -match $c.log } 5))
}
Check 'settings window is open' (Test-Panel)
Check 'update check ran' (Wait-Until { (Read-Log) -match 'update check(: latest| failed)' } 30)
if ((Read-Log) -match 'update check failed: (.*)') { Write-Host "  note  update check could not reach GitHub: $($Matches[1])" }
Check 'notch still running' ((Test-Notch) -and (Get-NotchProcess))
Check 'log has no panic or fatal error' ((Read-Log) -notmatch 'PANIC|fatal:')

Step 'Hot reload'
$cfg = Join-Path $Data 'config.toml'
# What the Settings window does: write config.toml, which the notch reloads.
$text = (Get-Content $cfg -Raw) -replace '(?m)^updates = true', 'updates = false'
$text = $text -replace '(?m)^start_with_windows = false', 'start_with_windows = true'
[IO.File]::WriteAllText($cfg, $text)
# $null while there is no entry (strict mode forbids reading a missing property)
$runValue = {
    $p = Get-ItemProperty $RunKey -ErrorAction SilentlyContinue
    if ($p -and $p.PSObject.Properties['DynamicNotch']) { $p.DynamicNotch } else { $null }
}
Check '"Start with Windows" turned on from config.toml' (Wait-Until { (& $runValue) -match 'dynamic-notch\.exe' } 5)
Write-Host "  Run entry: $(& $runValue)"
Start-Sleep -Seconds 2
Check 'notch survives a config change' ((Test-Notch) -and ((Read-Log) -notmatch 'PANIC'))
[IO.File]::AppendAllText($cfg, "`n[appearance`n")
Start-Sleep -Seconds 2
Check 'notch survives a broken config.toml' ((Test-Notch) -and ((Read-Log) -notmatch 'PANIC'))

Step 'Quit'
Check 'quit ends the process' (Stop-Notch)

Step 'Uninstall (silent)'
cmdkey "/generic:$TestCred" /user:DynamicNotch /pass:smoke-test *> $null
$installLocation = (Get-ItemProperty $UninstallKey).InstallLocation
Uninstall
Check 'program files removed' (Wait-Until { -not (Test-Path $Exe) } 30)
Check 'uninstall entry removed' (Wait-Until { -not (Test-Path $UninstallKey) } 10)
Check '"Start with Windows" entry removed' (Wait-Until { $null -eq (& $runValue) } 15)
$left = & $runValue
if ($left) { Write-Host "  Run entry left: $left`n  install location: $installLocation" }
Check 'settings folder kept' (Test-Path $cfg)
Check 'saved API key kept by a silent uninstall' ((cmdkey "/list:$TestCred" | Out-String) -match [regex]::Escape($TestCred))
cmdkey "/delete:$TestCred" *> $null

# ---------------------------------------------------------------------------

if ($script:Failures.Count) {
    Show-Log
    Write-Host "`n$($script:Failures.Count) check(s) failed:" -ForegroundColor Red
    $script:Failures | ForEach-Object { Write-Host "  - $_" -ForegroundColor Red }
    exit 1
}
Write-Host "`nAll smoke checks passed." -ForegroundColor Green
