<#
.SYNOPSIS
  Build Ralphy from the source folder, replace the installed binary, and
  restart the daemon (Windows, then the WSL peer). No agent needed.

.DESCRIPTION
  The update runs in a hidden process that Windows starts through WMI. It is
  not a child of this window or of the daemon, so it finishes even when the
  restart closes the console you ran this from. It is temporary: it ends when
  the update ends, and a build that runs over 60 minutes is stopped with its
  whole process tree. This window shows the log as it is written; Ctrl+C
  stops the watching, not the update.

  The daemon's own children are not touched: when the daemon stops, its
  consoles stop with it, as always.

  Phases, and what each failure leaves:
    1/4 Build Windows. A failed build changes nothing.
    2/4 Build the WSL peer. A failed build changes nothing on Windows.
        Then: "replacing in 5 s", press C in this window to cancel.
    3/4 Free the daemon port (only a ralphy.exe is stopped), keep a copy of
        the installed binary (ralphy.exe.prev), put the new one in place, and
        run `ralphy daemon restart`. If the new daemon does not answer, the
        previous binary is put back and started again.
    4/4 Restart the WSL peer the same way.
  Then, when no Ralphy icon shows, add Ralphy to the Start menu and start the
  tray with no window. It is left alone after `daemon install --no-tray`, with
  no desktop session, and as administrator. A failure here is only a warning.

  Other ralphy processes (a `ralphy run` in a terminal, for example) are NOT
  stopped: they keep their version until they end. The log lists them.

  The last log line is `RESULT: <OK|FAILED|CANCELLED|DOWN> - <text>`. When this
  computer has a WSL peer that could not be updated, the text says so and why;
  the result is still OK, because Windows was updated.
  Exit codes: 0 OK, 1 FAILED (the previous version runs), 2 DOWN (no daemon
  runs), 3 the update process ended with no result, 4 CANCELLED.

.PARAMETER Repo
  The source folder. It builds what is there now, with uncommitted changes.
  Default: the repository this script is in.
.PARAMETER Distro
  The WSL distribution of the peer daemon. Default: the default WSL
  distribution. The peer is updated only when its systemd user unit
  ralphy-daemon is active and runs a cargo build (.../release/ralphy).
.PARAMETER SkipWsl
  Update only Windows.
.PARAMETER ScrollProbe
  Build the Windows daemon with the scroll probe: the ADE then records
  how smooth each console scroll is, in probe/scroll.jsonl of the store. A
  release never has it. The WSL peer is built without it.
.PARAMETER GDriveClient
  The OAuth client file downloaded from Google Cloud ("TVs and Limited Input
  devices"). Both builds embed its client id and secret, so the daemon can
  connect Google Drive. The values pass in the environment of the build only,
  never on a command line or in the log. Default: .ralphy/gdrive-client.json
  in the source folder, when it exists. With no file, the build has no Google
  Drive, as a build from source always had.
.PARAMETER Yes
  Do not ask before the restart closes the open consoles. Needed when nobody
  can answer (an agent, a pipe).
.PARAMETER Delay
  Seconds between "build OK" and the replacement, to cancel with C. 0
  replaces at once.
.PARAMETER Rollback
  Put back the binaries of the last update (ralphy.exe.prev and the WSL
  ralphy.prev) and restart.
.PARAMETER Status
  Show the end of the last update's log.

.EXAMPLE
  scripts/update-ralphy.ps1
.EXAMPLE
  scripts/update-ralphy.ps1 -SkipWsl -Yes -Delay 0
.EXAMPLE
  scripts/update-ralphy.ps1 -ScrollProbe
.EXAMPLE
  scripts/update-ralphy.ps1 -GDriveClient C:/keys/client.json
.EXAMPLE
  scripts/update-ralphy.ps1 -Rollback
#>
#Requires -Version 7.2
[CmdletBinding()]
param(
    [string]$Repo = (Split-Path $PSScriptRoot -Parent),
    [string]$Distro = '',
    [switch]$SkipWsl,
    [switch]$ScrollProbe,
    [string]$GDriveClient = '',
    [switch]$Yes,
    [ValidateRange(0, 60)][int]$Delay = 5,
    [switch]$Rollback,
    [switch]$Status,
    # Used only by the hidden worker that this script starts.
    [switch]$Worker,
    [string]$Log,
    [string]$Bin,
    [string]$Store,
    [int]$Port = 0,
    [string]$TargetDir,
    [string]$WslNotUpdated = ''
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$BuildTimeoutMinutes = 60
$Self = $PSCommandPath
# No -Distro: wsl.exe uses the default distribution.
$WslTarget = if ($Distro) { @('-d', $Distro) } else { @() }
$WslName = if ($Distro) { $Distro } else { 'default WSL distribution' }

# ---------------------------------------------------------------- shared

function Get-StoreDir {
    if ($env:RALPHY_DAEMON_DIR) { return $env:RALPHY_DAEMON_DIR }
    return (Join-Path $HOME '.ralphy')
}

# daemon.pid holds `pid=N`, `exe=PATH` and one `arg=X` line per argument.
function Read-PidFile([string]$storeDir) {
    $file = Join-Path $storeDir 'daemon.pid'
    $info = [ordered]@{ Pid = 0; Exe = $null; Args = @() }
    if (-not (Test-Path $file)) { return [pscustomobject]$info }
    foreach ($line in Get-Content $file) {
        if ($line -match '^pid=(\d+)$') { $info.Pid = [int]$Matches[1] }
        elseif ($line -match '^exe=(.+)$') { $info.Exe = $Matches[1] }
        elseif ($line -match '^arg=(.*)$') { $info.Args += $Matches[1] }
    }
    return [pscustomobject]$info
}

# The port of the daemon: --port in its recorded arguments, else the port in daemon.toml, else 7257.
function Get-DaemonPort([string[]]$Argv, [string]$StoreDir) {
    for ($i = 0; $i -lt $Argv.Count; $i++) {
        if ($Argv[$i] -eq '--port' -and $i + 1 -lt $Argv.Count) { return [int]$Argv[$i + 1] }
        if ($Argv[$i] -match '^--port=(\d+)$') { return [int]$Matches[1] }
    }
    $file = Join-Path $StoreDir 'daemon.toml'
    if (Test-Path $file) {
        foreach ($line in Get-Content $file) {
            if ($line -match '^\s*port\s*=\s*(\d+)') { return [int]$Matches[1] }
        }
    }
    return 7257
}

# The installed binary: the one the daemon was started from, else the one on PATH.
function Resolve-InstalledBin($pidInfo) {
    if ($pidInfo.Exe) {
        $path = $pidInfo.Exe -replace '^\\\\\?\\', ''
        $path = $path -replace '(\.old)(\.\d+)?$', ''
        if (Test-Path $path) { return $path }
    }
    $cmd = Get-Command ralphy -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($cmd) { return $cmd.Source }
    return (Join-Path $HOME '.cargo\bin\ralphy.exe')
}

# The listen table can miss a live listener: on 2026-11-02 (Windows build 26300)
# Get-NetTCPConnection and `netstat -a` both left out the daemon's port and the
# system ports. An empty answer here is not proof that the port is free.
function Get-PortOwner([int]$port) {
    $conn = Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $conn) { return $null }
    return Get-CimInstance Win32_Process -Filter "ProcessId=$($conn.OwningProcess)" -ErrorAction SilentlyContinue
}

function Test-PortAnswer([int]$port) {
    try {
        Invoke-WebRequest -Uri "http://127.0.0.1:$port/" -TimeoutSec 3 -NoProxy -SkipHttpErrorCheck | Out-Null
        return $true
    } catch {
        return $false
    }
}

# Whether a secret file is sealed. It reads the first bytes only and prints none of them.
function Test-SealedFile([string]$path) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return $false }
    $mark = [Text.Encoding]::ASCII.GetBytes('RALPHY-SEALED')
    $first = [byte[]]::new($mark.Length)
    $stream = [IO.File]::Open($path, 'Open', 'Read', 'ReadWrite, Delete')
    # One `Read` can give fewer bytes than asked, and .NET 6 has no `ReadAtLeast`.
    $read = 0
    try {
        do {
            $count = $stream.Read($first, $read, $first.Length - $read)
            $read += $count
        } while ($count -gt 0 -and $read -lt $first.Length)
    } finally { $stream.Dispose() }
    return ($read -eq $mark.Length) -and ([Text.Encoding]::ASCII.GetString($first) -ceq 'RALPHY-SEALED')
}

function Test-SealedStore([string]$storeDir) {
    foreach ($name in @('daemon-token', 'daemon-device-key', 'daemon-password', 'daemon-totp')) {
        if (Test-SealedFile (Join-Path $storeDir $name)) { return $true }
    }
    return $false
}

function Get-Version([string]$exe) {
    if (-not (Test-Path $exe)) { return 'none' }
    try { return ((& $exe --version 2>$null) | Select-Object -First 1) } catch { return 'unknown' }
}

# ---------------------------------------------------------------- WSL helper

# Written to a file with LF endings, so no quoting crosses the wsl.exe line.
$WslScript = @'
#!/usr/bin/env bash
set -euo pipefail
mode="$1"; repo="${2:-}"
pidf="$HOME/.ralphy/daemon.pid"
B="$HOME/ralphy-target-wsl/release/ralphy"
if [ -f "$pidf" ]; then
  e="$(sed -n 's/^exe=//p' "$pidf" | sed 's/ (deleted)$//')"
  [ -n "$e" ] && B="$e"
fi
case "$B" in
  */release/ralphy) ;;
  *) echo "the WSL daemon runs $B, which is not a cargo build: update it by hand"; exit 3 ;;
esac
T="${B%/release/ralphy}"
CARGO="$HOME/.cargo/bin/cargo"; [ -x "$CARGO" ] || CARGO=cargo
pid="$(systemctl --user show -p MainPID --value ralphy-daemon 2>/dev/null || true)"
# True when the peer daemon runs this file (same inode, so not a replaced one).
runs() { [ "${pid:-0}" -gt 0 ] && [ -e "$1" ] && [ "/proc/$pid/exe" -ef "$1" ]; }
case "$mode" in
  probe)
    systemctl --user is-active ralphy-daemon || true ;;
  build)
    # Cargo replaces $B. If the peer runs it, its exe would become
    # `(deleted)`, and every verb that spawns `ralphy` fails until a restart.
    # A renamed file keeps the inode, so the peer runs `ralphy.old` instead,
    # a name `daemon restart` still knows.
    if runs "$B"; then cp -f "$B" "$B.prev"; mv -f "$B" "$B.old"
    elif runs "$B.old"; then cp -f "$B.old" "$B.prev"
    elif [ -f "$B" ]; then cp -f "$B" "$B.prev"; fi
    cd "$repo"
    CARGO_TARGET_DIR="$T" "$CARGO" build --release --locked -p ralphy-cli --bin ralphy
    "$B" --version ;;
  restore)
    # A failed build: give the running binary its name back, no restart.
    if runs "$B.old"; then mv -f "$B.old" "$B"; fi ;;
  restart)
    "$B" daemon restart --yes
    rm -f "$B.old"
    "$B" --version ;;
  rollback)
    [ -f "$B.prev" ] || { echo "no previous WSL binary at $B.prev"; exit 4; }
    # A running executable cannot be written in place (ETXTBSY): rename over it.
    cp -f "$B.prev" "$B.tmp" && mv -f "$B.tmp" "$B"
    "$B" daemon restart --yes
    rm -f "$B.old"
    "$B" --version ;;
  version)
    if [ -f "$B" ]; then "$B" --version; else echo none; fi ;;
esac
'@

function Get-WslHelper([string]$storeDir) {
    $file = Join-Path $storeDir 'update-ralphy-wsl.sh'
    [System.IO.File]::WriteAllText($file, ($WslScript -replace "`r`n", "`n"))
    $linux = (& wsl.exe @WslTarget -- wslpath -a ($file -replace '\\', '/')) | Select-Object -First 1
    return $linux.Trim()
}

function Test-WslPeer([string]$storeDir) {
    if (-not (Get-Command wsl.exe -ErrorAction SilentlyContinue)) { return $false }
    try {
        $helper = Get-WslHelper $storeDir
        $state = (& wsl.exe @WslTarget -- bash $helper probe 2>$null) | Select-Object -Last 1
        return ($LASTEXITCODE -eq 0 -and $state -and $state.Trim() -eq 'active')
    } catch { return $false }
}

# Why a peer that this store knows in WSL is not updated; empty when it knows none.
function Get-WslSkipReason([string]$storeDir) {
    $known = @(Get-ChildItem -Path (Join-Path $storeDir 'peers') -Filter '*.toml' -ErrorAction SilentlyContinue |
            Where-Object {
                $text = Get-Content -LiteralPath $_.FullName -Raw
                $text -match '(?ms)^\[nudge\]\s*?$.*?^distro = "([^"]+)"' -and
                (-not $Distro -or $Matches[1] -eq $Distro)
            })
    if ($known.Count -eq 0) { return '' }
    try {
        & wsl.exe @WslTarget --cd / -e true 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) { return 'WSL does not answer' }
        $drive = '/mnt/' + $storeDir.Substring(0, 1).ToLowerInvariant()
        & wsl.exe @WslTarget --cd / -e ls -d "$drive/" 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) { return "WSL cannot read the Windows drive ($drive)" }
    } catch { return 'WSL does not start' }
    return 'its service ralphy-daemon does not run'
}

# ---------------------------------------------------------------- -Status

if ($Status) {
    $last = Join-Path (Get-StoreDir) 'update-ralphy.last'
    if (-not (Test-Path $last)) { Write-Host 'no update has run yet'; exit 0 }
    $logPath = (Get-Content $last -Raw).Trim()
    Write-Host "log: $logPath"
    Get-Content $logPath -Tail 40
    exit 0
}

# ---------------------------------------------------------------- foreground

function Write-LogLine([string]$line) {
    $color = 'Gray'
    if ($line -match '^RESULT: OK') { $color = 'Green' }
    elseif ($line -match '^RESULT: CANCELLED') { $color = 'Yellow' }
    elseif ($line -match '^RESULT: ') { $color = 'Red' }
    elseif ($line -match '^PHASE: ') { $color = 'Cyan' }
    elseif ($line -match '^\s*error(\[E\d+\])?:' -or $line -match '\] ERROR: ') { $color = 'Red' }
    elseif ($line -match '^\s*warning:' -or $line -match '\] WARNING: ') { $color = 'Yellow' }
    Write-Host $line -ForegroundColor $color
}

# "Build OK, replacing in N s": C in this window cancels, through a file the
# worker reads. With no keyboard (an agent, a pipe) it only waits.
function Wait-ReplaceCountdown([int]$seconds, [string]$cancelFile) {
    $interactive = -not [Console]::IsInputRedirected
    Write-Host ''
    Write-Host "Build OK. Replacing in $seconds s: the daemon restarts and its consoles close." -ForegroundColor Green
    if ($interactive) { Write-Host 'Press C to cancel (the build is kept, nothing is replaced).' -ForegroundColor Green }
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        if ($interactive -and [Console]::KeyAvailable) {
            $key = [Console]::ReadKey($true)
            if ($key.Key -eq [ConsoleKey]::C) {
                Set-Content -Path $cancelFile -Value 'cancel'
                Write-Host 'cancel requested' -ForegroundColor Yellow
                return
            }
        }
        Start-Sleep -Milliseconds 100
    }
    Write-Host ''
}

if (-not $Worker) {
    $storeDir = Get-StoreDir
    $pidInfo = Read-PidFile $storeDir
    $installed = Resolve-InstalledBin $pidInfo
    $daemonPort = Get-DaemonPort -Argv $pidInfo.Args -StoreDir $storeDir
    $lock = Join-Path $storeDir 'update-ralphy.lock'
    $cancelFile = Join-Path $storeDir 'update-ralphy.cancel'

    if (Test-Path $lock) {
        $holder = [int]((Get-Content $lock -Raw).Trim())
        $proc = Get-Process -Id $holder -ErrorAction SilentlyContinue
        if ($proc -and $proc.ProcessName -eq 'pwsh') {
            Write-Host "an update is already running (pid $holder). Watch it with: $Self -Status" -ForegroundColor Yellow
            exit 1
        }
        Remove-Item $lock -Force
    }
    Remove-Item $cancelFile -Force -ErrorAction SilentlyContinue
    if (-not $Rollback -and -not (Test-Path (Join-Path $Repo 'Cargo.toml'))) {
        throw "no Cargo.toml in $Repo"
    }
    if ($Rollback -and -not (Test-Path "$installed.prev")) {
        throw "no previous binary at $installed.prev: nothing to roll back to"
    }

    Write-Host ''
    if ($Rollback) {
        Write-Host "Roll back to: $(Get-Version "$installed.prev")"
        if (Test-SealedStore $storeDir) {
            Write-Host 'The secrets of this store are sealed: a version from before that cannot read them.' -ForegroundColor Yellow
        }
    } else {
        $branch = (& git -C $Repo branch --show-current 2>$null)
        $head = (& git -C $Repo log -1 --format='%h %s' 2>$null)
        $dirty = @(& git -C $Repo status --porcelain 2>$null).Count
        Write-Host "Source:    $Repo"
        Write-Host "Branch:    $branch  ($head)"
        if ($dirty -gt 0) { Write-Host "           $dirty uncommitted file(s) are built too" -ForegroundColor Yellow }
        if ($branch -and $branch -ne 'main') { Write-Host '           this is not main' -ForegroundColor Yellow }
    }
    Write-Host "Installed: $installed  ($(Get-Version $installed))"
    Write-Host "Daemon:    port $daemonPort, pid $($pidInfo.Pid)"
    $wsl = (-not $SkipWsl) -and (Test-WslPeer $storeDir)
    if ($ScrollProbe) { Write-Host 'Probe:     the Windows daemon is built with the scroll probe' -ForegroundColor Yellow }
    $wslReason = if ($wsl -or $SkipWsl) { '' } else { Get-WslSkipReason $storeDir }
    if ($wslReason) {
        Write-Host "WSL peer:  NOT updated: $wslReason" -ForegroundColor Yellow
    } else {
        Write-Host "WSL peer:  $(if ($wsl) { "$WslName, updated after Windows" } elseif ($SkipWsl) { 'skipped (-SkipWsl)' } else { 'not found, skipped' })"
    }

    # The restart ends every console of the daemon and the agents inside.
    if (-not $Yes) {
        $headers = @{}
        $tokenFile = Join-Path $storeDir 'daemon-token'
        # Only Ralphy opens a sealed token. A daemon with no login answers without one.
        if ((Test-Path $tokenFile) -and -not (Test-SealedFile $tokenFile)) {
            $token = (Get-Content $tokenFile -Raw).Trim()
            if ($token) { $headers['Authorization'] = "Bearer $token" }
        }
        $listening = Test-PortAnswer $daemonPort
        $consoles = $null
        if ($listening) {
            try {
                # A JSON array comes back as one object: enumerate it, or `[]` counts as one.
                $reply = Invoke-RestMethod -Uri "http://127.0.0.1:$daemonPort/api/sessions?local=1" -Headers $headers -TimeoutSec 3 -NoProxy
                $consoles = @($reply | Where-Object { $null -ne $_ })
            } catch { $consoles = $null }
        }
        if ($listening -and ($null -eq $consoles -or $consoles.Count -gt 0)) {
            Write-Host ''
            if ($null -eq $consoles) {
                Write-Host 'The open consoles could not be counted.' -ForegroundColor Yellow
            } else {
                Write-Host "$($consoles.Count) console(s) open. The restart closes them and stops the agents inside:" -ForegroundColor Yellow
                foreach ($c in $consoles) {
                    $field = { param($o, $n) if ($o.PSObject.Properties[$n]) { $o.$n } else { $null } }
                    $name = & $field $c 'name'
                    if (-not $name) { $name = "$(& $field $c 'repo') ($(& $field $c 'agent'))" }
                    Write-Host "  $name"
                }
            }
            if ($wsl) { Write-Host 'The consoles of the WSL peer close too.' -ForegroundColor Yellow }
            Write-Host 'Consoles opened while it builds are closed as well.'
            if ([Console]::IsInputRedirected) {
                Write-Host 'nobody can answer here: run again with -Yes to go on. Nothing changed.' -ForegroundColor Red
                exit 1
            }
            $answer = Read-Host 'Continue? [y/N]'
            if ($answer.Trim().ToLower() -notin @('y', 'yes', 's', 'sim')) { Write-Host 'nothing changed'; exit 0 }
        }
    }

    # Is this window inside the daemon's process tree (a workbench console)?
    $inside = $false
    if ($pidInfo.Pid -gt 0) {
        $p = $PID
        for ($i = 0; $i -lt 32; $i++) {
            $proc = Get-CimInstance Win32_Process -Filter "ProcessId=$p" -ErrorAction SilentlyContinue
            if (-not $proc -or $proc.ParentProcessId -in @(0, $p)) { break }
            if ($proc.ParentProcessId -eq $pidInfo.Pid) { $inside = $true; break }
            $p = $proc.ParentProcessId
        }
    }

    $logDir = Join-Path $storeDir 'update-logs'
    New-Item -ItemType Directory -Force -Path $logDir | Out-Null
    Get-ChildItem $logDir -Filter 'update-*.log' | Sort-Object LastWriteTime -Descending | Select-Object -Skip 19 | Remove-Item -Force
    $logPath = Join-Path $logDir ('update-{0:yyyyMMdd-HHmmss}.log' -f (Get-Date))
    Set-Content -Path (Join-Path $storeDir 'update-ralphy.last') -Value $logPath
    New-Item -ItemType File -Force -Path $logPath | Out-Null

    $pwsh = (Get-Process -Id $PID).Path
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Repo 'target' }
    $argv = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"", '-Worker',
        '-Log', "`"$logPath`"", '-Repo', "`"$Repo`"", '-Bin', "`"$installed`"", '-Store', "`"$storeDir`"",
        '-Port', $daemonPort, '-TargetDir', "`"$target`"", '-Delay', $Delay)
    if ($Distro) { $argv += @('-Distro', $Distro) }
    if (-not $wsl) { $argv += '-SkipWsl' }
    if ($wslReason) { $argv += @('-WslNotUpdated', "`"$wslReason`"") }
    if ($ScrollProbe) { $argv += '-ScrollProbe' }
    $client = if ($GDriveClient) { $GDriveClient } else { Join-Path $Repo '.ralphy\gdrive-client.json' }
    if (Test-Path -LiteralPath $client) {
        $argv += @('-GDriveClient', "`"$((Resolve-Path -LiteralPath $client).Path)`"")
    } elseif ($GDriveClient) {
        throw "no Google Drive client file at $GDriveClient"
    }
    if ($Rollback) { $argv += '-Rollback' }
    $startup = New-CimInstance -ClassName Win32_ProcessStartup -ClientOnly -Property @{ ShowWindow = [uint16]0 }
    $created = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{
        CommandLine               = "`"$pwsh`" $($argv -join ' ')"
        CurrentDirectory          = $Repo
        ProcessStartupInformation = $startup
    }
    if ($created.ReturnValue -ne 0) { throw "could not start the update process (Win32_Process.Create returned $($created.ReturnValue))" }
    $workerPid = [int]$created.ProcessId

    Write-Host ''
    Write-Host "Update running in process $workerPid. Log: $logPath"
    Write-Host "Ctrl+C stops watching only; the update goes on. Later: $Self -Status"
    if ($inside) { Write-Host 'This window is an ADE console: it closes when the daemon restarts.' -ForegroundColor Yellow }
    Write-Host ''

    $seen = 0
    $result = $null
    while ($true) {
        $lines = @()
        try { $lines = @(Get-Content -Path $logPath -Encoding utf8 -ErrorAction Stop) } catch { $lines = @() }
        for (; $seen -lt $lines.Count; $seen++) {
            $line = $lines[$seen]
            if ($line -match '^COUNTDOWN: (\d+)$') {
                Wait-ReplaceCountdown ([int]$Matches[1]) $cancelFile
                continue
            }
            Write-LogLine $line
            if ($line -match '^RESULT: (OK|FAILED|CANCELLED|DOWN)') { $result = $Matches[1] }
        }
        if ($result) { break }
        if (-not (Get-Process -Id $workerPid -ErrorAction SilentlyContinue)) {
            Start-Sleep -Milliseconds 500
            $tail = @(Get-Content -Path $logPath -Encoding utf8 -ErrorAction SilentlyContinue)
            if ($tail.Count -gt $seen) { continue }
            Write-Host "the update process ended without a result: see $logPath" -ForegroundColor Red
            exit 3
        }
        Start-Sleep -Milliseconds 500
    }
    switch ($result) { 'OK' { exit 0 } 'FAILED' { exit 1 } 'CANCELLED' { exit 4 } default { exit 2 } }
}

# ---------------------------------------------------------------- worker

# The daemon this worker restarts inherits its environment. The default
# store needs no variable, and a daemon should not carry one it does not need.
$defaultStore = [System.IO.Path]::GetFullPath((Join-Path $HOME '.ralphy')).TrimEnd('\')
if ([System.IO.Path]::GetFullPath($Store).TrimEnd('\') -ne $defaultStore) {
    $env:RALPHY_DAEMON_DIR = $Store
}
if ($TargetDir) { $env:CARGO_TARGET_DIR = $TargetDir }

# The Google Drive client goes to both builds in the environment; WSLENV
# carries the two variables into wsl.exe. Nothing writes their values.
function Set-GDriveClient([string]$file) {
    if (-not $file) { return 'none (no client file; the build has no Google Drive)' }
    $doc = Get-Content -LiteralPath $file -Raw | ConvertFrom-Json
    $client = if ($doc.PSObject.Properties['installed']) { $doc.installed } else { $doc }
    if (-not $client.client_id -or -not $client.client_secret) {
        throw "$file has no client_id and client_secret"
    }
    $env:RALPHY_GDRIVE_CLIENT_ID = $client.client_id
    $env:RALPHY_GDRIVE_CLIENT_SECRET = $client.client_secret
    $pass = 'RALPHY_GDRIVE_CLIENT_ID:RALPHY_GDRIVE_CLIENT_SECRET'
    $env:WSLENV = if ($env:WSLENV) { "$($env:WSLENV):$pass" } else { $pass }
    return "client from $file"
}
$lock = Join-Path $Store 'update-ralphy.lock'
$cancelFile = Join-Path $Store 'update-ralphy.cancel'
Set-Content -Path $lock -Value $PID

# A build that hangs (a stuck cargo lock, a wedged WSL) must not leave this
# process behind: past the limit it ends with its whole tree (cargo, rustc).
# Armed only around the builds; nothing is replaced while it is armed.
Add-Type -TypeDefinition @'
using System;
using System.Diagnostics;
using System.IO;
using System.Threading;
public static class UpdateRalphyWatchdog {
    static Timer timer;
    public static void Arm(int minutes, string log, string lockPath) {
        Disarm();
        timer = new Timer(_ => {
            try { File.AppendAllText(log, "RESULT: FAILED - the build ran over " + minutes + " minutes and was stopped. Nothing was replaced.\n"); } catch (IOException) { }
            try { File.Delete(lockPath); } catch (IOException) { }
            Process.GetCurrentProcess().Kill(true);
        }, null, minutes * 60000, Timeout.Infinite);
    }
    public static void Disarm() {
        if (timer != null) { timer.Dispose(); timer = null; }
    }
}
'@

function Write-LogEntry([string]$text) {
    Add-Content -Path $Log -Value ('[{0:HH:mm:ss}] {1}' -f (Get-Date), $text) -Encoding utf8
}
function Write-Phase([string]$text) { Add-Content -Path $Log -Value "PHASE: $text" -Encoding utf8 }
function Write-Result([string]$text) { Add-Content -Path $Log -Value "RESULT: $text" -Encoding utf8 }

# Run a native program with its output in the log; return its exit code.
function Invoke-Logged([string]$what, [scriptblock]$run) {
    Write-LogEntry $what
    & $run *>> $Log
    return $LASTEXITCODE
}

# Repeat the compiler's error lines at the end, so a failed build reads in one place.
function Write-BuildError([int]$fromLine) {
    $errors = @(Get-Content -Path $Log -Encoding utf8 | Select-Object -Skip $fromLine |
        Where-Object { $_ -match '^\s*error(\[E\d+\])?:' })
    if ($errors.Count -eq 0) { return }
    Write-LogEntry "the build errors ($($errors.Count)):"
    foreach ($e in $errors) { Add-Content -Path $Log -Value "  $e" -Encoding utf8 }
}

function Get-LogLineCount { return @(Get-Content -Path $Log -Encoding utf8).Count }

# The window counts down and may drop the cancel file; with no window, this only waits.
function Wait-Cancel {
    if ($Delay -le 0) { return $false }
    Add-Content -Path $Log -Value "COUNTDOWN: $Delay" -Encoding utf8
    $deadline = (Get-Date).AddSeconds($Delay)
    while ((Get-Date) -lt $deadline) {
        if (Test-Path $cancelFile) { Remove-Item $cancelFile -Force; return $true }
        Start-Sleep -Milliseconds 200
    }
    if (Test-Path $cancelFile) { Remove-Item $cancelFile -Force; return $true }
    return $false
}

$wsl = -not $SkipWsl
$wslSkipped = if ($WslNotUpdated) { "WSL peer skipped: $WslNotUpdated" } else { 'WSL peer skipped' }
$wslHelper = $null
$prev = "$Bin.prev"
$before = Get-Version $Bin
$beforeWsl = $null

function Restart-Windows([string]$why) {
    $code = Invoke-Logged "ralphy daemon restart ($why)" { & $Bin daemon restart --yes }
    if ($code -ne 0) { return $false }
    # The restart said yes; check it: a recorded pid that is alive, and the port
    # answers. The daemon writes its pid file only after it has bound the port,
    # and after the restart returns, so the check waits for it. The listen table
    # only vetoes: it can miss the daemon (see Get-PortOwner), but a listener it
    # names must be the recorded pid.
    $deadline = (Get-Date).AddSeconds(15)
    do {
        $info = Read-PidFile $Store
        $running = if ($info.Pid -gt 0) { Get-Process -Id $info.Pid -ErrorAction SilentlyContinue } else { $null }
        $answers = $running -and (Test-PortAnswer $Port)
        if ($answers) { break }
        Start-Sleep -Milliseconds 500
    } while ((Get-Date) -lt $deadline)
    if (-not $running) { Write-LogEntry 'ERROR: no daemon is recorded as running after the restart'; return $false }
    if (-not $answers) { Write-LogEntry "ERROR: daemon pid $($info.Pid) runs, but nothing answers on port $Port"; return $false }
    $owner = Get-PortOwner $Port
    if ($owner -and $owner.ProcessId -ne $info.Pid) {
        Write-LogEntry "ERROR: daemon pid $($info.Pid) runs, but port $Port is held by pid $($owner.ProcessId)"
        return $false
    }
    Write-LogEntry "daemon pid $($info.Pid) runs $($running.Path) and listens on port $Port"
    return $true
}

# A name that `ralphy daemon restart` still knows as this program: it strips
# `.old` and `.old.<digits>`. Any other name makes it think the pid was reused,
# and then it does not stop the daemon.
function Get-ParkName {
    $parked = "$Bin.old"
    if (Test-Path $parked) {
        try { Remove-Item -LiteralPath $parked -Force } catch { $parked = "$Bin.old.{0:yyyyMMddHHmmss}" -f (Get-Date) }
    }
    return $parked
}

# Put the previous binary back. The failed one is parked, not deleted: it may
# still be running.
function Restore-Windows {
    if (-not (Test-Path $prev)) { Write-LogEntry "ERROR: no previous binary at $prev"; return $false }
    $failed = Get-ParkName
    if (Test-Path $Bin) { Move-Item -LiteralPath $Bin -Destination $failed -Force }
    Copy-Item -LiteralPath $prev -Destination $Bin -Force
    Write-LogEntry "put back $(Get-Version $Bin); the replaced binary is parked at $failed"
    return (Restart-Windows 'previous version')
}

function Clear-Port {
    $owner = Get-PortOwner $Port
    if (-not $owner) { return $true }
    $info = Read-PidFile $Store
    if ($owner.ProcessId -eq $info.Pid) { return $true }   # the daemon itself; the restart stops it
    $leaf = if ($owner.ExecutablePath) { Split-Path $owner.ExecutablePath -Leaf } else { $owner.Name }
    if ($leaf -match '^ralphy\.exe') {
        Write-LogEntry "port $Port is held by ralphy pid $($owner.ProcessId), not the recorded daemon: stopping it"
        Write-LogEntry "  $($owner.CommandLine)"
        Stop-Process -Id $owner.ProcessId -Force
        Start-Sleep -Seconds 1
        return -not (Get-PortOwner $Port)
    }
    Write-LogEntry "ERROR: port $Port is held by $leaf (pid $($owner.ProcessId)), which is not Ralphy. Stop it by hand."
    return $false
}

# What `daemon status` says about the tray; empty where no tray can show. Only this
# line goes to the log: the status can also hold the setup link.
function Get-TrayLine {
    $line = @(& $Bin daemon status 2>$null) -match '^tray: ' | Select-Object -First 1
    if ($line) { return $line }
    return ''
}

# End with the icon showing (ADR-0097 D23); return a note for the result line.
# A tray that runs already starts itself again from the new binary.
function Show-Tray {
    try {
        $line = Get-TrayLine
        Write-LogEntry $(if ($line) { $line } else { 'tray: no desktop session' })
        if ($line -notlike 'tray: not running*') { return '' }
        $me = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
        if ($me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
            Write-LogEntry 'the tray was not started as administrator: open Ralphy from the Start menu'
            return ''
        }
        $code = Invoke-Logged 'ralphy tray install' { & $Bin tray install }
        if ($code -ne 0) { throw "ralphy tray install failed (exit $code)" }
        # The tray may start a daemon later: it gets none of the build's variables.
        foreach ($name in 'RALPHY_GDRIVE_CLIENT_ID', 'RALPHY_GDRIVE_CLIENT_SECRET', 'CARGO_TARGET_DIR') {
            Remove-Item "Env:$name" -ErrorAction SilentlyContinue
        }
        $trayLog = Join-Path $Store 'tray.log'
        Start-Process -FilePath (Join-Path (Split-Path $Bin) 'ralphyw.exe') -ArgumentList "--log `"$trayLog`" tray --no-window"
        $deadline = (Get-Date).AddSeconds(10)
        while ((Get-TrayLine) -ne 'tray: running') {
            if ((Get-Date) -ge $deadline) { throw "the tray did not start: see $trayLog" }
            Start-Sleep -Milliseconds 500
        }
        Write-LogEntry 'started the tray'
        return '; tray started'
    } catch {
        Write-LogEntry "WARNING: $($_.Exception.Message). Open Ralphy with: ralphy open"
        return '; the tray did not start, run: ralphy open'
    }
}

try {
    Write-LogEntry "update-ralphy worker pid $PID"
    Write-LogEntry "installed: $Bin ($before)"
    if ($wsl) {
        $wslHelper = Get-WslHelper $Store
        $beforeWsl = (& wsl.exe @WslTarget -- bash $wslHelper version 2>$null) | Select-Object -Last 1
        Write-LogEntry "WSL peer: $beforeWsl"
    }

    if (-not $Rollback) { Write-LogEntry "Google Drive: $(Set-GDriveClient $GDriveClient)" }

    if ($Rollback) {
        if (Wait-Cancel) { Write-Result 'CANCELLED - nothing was rolled back'; exit 4 }
        Write-Phase 'roll back Windows'
        if (-not (Restore-Windows)) { Write-Result 'DOWN - the previous version did not start either. See the daemon.log in the store.'; exit 2 }
        if ($wsl) {
            Write-Phase 'roll back the WSL peer'
            $code = Invoke-Logged 'WSL: put back the previous binary and restart' { & wsl.exe @WslTarget -- bash $wslHelper rollback }
            if ($code -ne 0) { Write-Result "FAILED - Windows rolled back to $(Get-Version $Bin); the WSL peer did not (exit $code)"; exit 1 }
        }
        Write-Result "OK - rolled back to $(Get-Version $Bin)"
        exit 0
    }

    # Nothing is replaced until both builds pass.
    [UpdateRalphyWatchdog]::Arm($BuildTimeoutMinutes, $Log, $lock)
    Write-Phase "1/4 build Windows ($Repo)"
    $mark = Get-LogLineCount
    # The scroll probe is a Cargo feature that no release turns on (ADR-0084).
    $features = if ($ScrollProbe) { @('--features', 'scroll-probe') } else { @() }
    # `ralphyw` is the launcher the daemon's Startup shortcut opens.
    $code = Invoke-Logged ("cargo build --release --locked -p ralphy-cli --bin ralphy --bin ralphyw $($features -join ' ')".Trim()) {
        & cargo build --release --locked -p ralphy-cli --bin ralphy --bin ralphyw @features --manifest-path (Join-Path $Repo 'Cargo.toml')
    }
    if ($code -ne 0) {
        [UpdateRalphyWatchdog]::Disarm()
        Write-BuildError $mark
        Write-Result "FAILED - the Windows build failed (exit $code). Nothing changed."
        exit 1
    }
    $built = Join-Path $TargetDir 'release\ralphy.exe'
    if (-not (Test-Path $built)) { [UpdateRalphyWatchdog]::Disarm(); Write-Result "FAILED - no binary at $built. Nothing changed."; exit 1 }
    $newVersion = Get-Version $built
    Write-LogEntry "built $newVersion"

    if ($wsl) {
        $repoLinux = ((& wsl.exe @WslTarget -- wslpath -a ($Repo -replace '\\', '/')) | Select-Object -First 1).Trim()
        Write-Phase "2/4 build the WSL peer ($WslName, $repoLinux)"
        $mark = Get-LogLineCount
        $code = Invoke-Logged 'cargo build --release --locked -p ralphy-cli --bin ralphy (WSL)' { & wsl.exe @WslTarget -- bash $wslHelper build $repoLinux }
        if ($code -ne 0) {
            [UpdateRalphyWatchdog]::Disarm()
            Write-BuildError $mark
            Invoke-Logged 'WSL: giving the running binary its name back' { & wsl.exe @WslTarget -- bash $wslHelper restore } | Out-Null
            Write-Result "FAILED - the WSL build failed (exit $code). Windows was not changed."
            exit 1
        }
    } else {
        Write-Phase "2/4 $wslSkipped"
    }
    [UpdateRalphyWatchdog]::Disarm()

    $runningInfo = Read-PidFile $Store
    $runningProc = if ($runningInfo.Pid) { Get-Process -Id $runningInfo.Pid -ErrorAction SilentlyContinue } else { $null }
    $same = (Test-Path $Bin) -and ((Get-FileHash $built).Hash -eq (Get-FileHash $Bin).Hash)
    if ($same -and $runningProc -and $runningProc.Path -eq $Bin -and -not $wsl) {
        $trayNote = Show-Tray
        Write-Result "OK - already current: $newVersion. Nothing was restarted$trayNote."
        exit 0
    }

    if (Wait-Cancel) { Write-Result "CANCELLED - $newVersion is built in $TargetDir; nothing was replaced"; exit 4 }

    Write-Phase '3/4 replace and restart Windows'
    if (-not (Clear-Port)) { Write-Result 'FAILED - the daemon port is not free. Nothing was replaced.'; exit 1 }

    # A running image can be renamed but not overwritten.
    if (-not $same) {
        if (Test-Path $Bin) {
            Copy-Item -LiteralPath $Bin -Destination $prev -Force
            Move-Item -LiteralPath $Bin -Destination (Get-ParkName) -Force
        }
        Copy-Item -LiteralPath $built -Destination $Bin -Force
        # The launcher runs only for a moment at sign-in, so it is not in use here.
        Copy-Item -LiteralPath (Join-Path (Split-Path $built) 'ralphyw.exe') -Destination (Split-Path $Bin) -Force
        Write-LogEntry "installed $newVersion at $Bin (previous kept at $prev)"
    }

    if (-not (Restart-Windows 'new version')) {
        Write-LogEntry 'WARNING: the new daemon did not come up; putting the previous version back'
        if (Restore-Windows) {
            Write-Result "FAILED - $newVersion did not start; $(Get-Version $Bin) runs again. See the daemon.log in the store."
            exit 1
        }
        Write-Result 'DOWN - neither version started. See the daemon.log in the store.'
        exit 2
    }

    $wslNote = ''
    if ($wsl) {
        Write-Phase '4/4 restart the WSL peer'
        $code = Invoke-Logged 'WSL: ralphy daemon restart' { & wsl.exe @WslTarget -- bash $wslHelper restart }
        if ($code -ne 0) {
            Write-LogEntry 'WARNING: the WSL daemon did not come up; putting its previous binary back'
            $back = Invoke-Logged 'WSL: rollback' { & wsl.exe @WslTarget -- bash $wslHelper rollback }
            $wslNote = if ($back -eq 0) { "; the WSL peer failed and runs $beforeWsl again" } else { '; the WSL peer is DOWN' }
        } else {
            $wslNote = '; WSL peer updated'
        }
    } else {
        Write-Phase "4/4 $wslSkipped"
        if ($WslNotUpdated) { $wslNote = "; the WSL peer was NOT updated: $WslNotUpdated" }
    }

    foreach ($old in Get-ChildItem -Path (Split-Path $Bin) -Filter 'ralphy.exe.old*' -ErrorAction SilentlyContinue) {
        try { Remove-Item -LiteralPath $old.FullName -Force } catch { Write-LogEntry "kept $($old.Name): still in use" }
    }
    $daemonPid = (Read-PidFile $Store).Pid
    $others = @(Get-CimInstance Win32_Process -Filter "Name LIKE 'ralphy%'" -ErrorAction SilentlyContinue |
            Where-Object { $_.ProcessId -ne $daemonPid })
    if ($others.Count -gt 0) {
        Write-LogEntry 'these ralphy processes still run the version they started with (not stopped):'
        foreach ($o in $others) { Write-LogEntry "  pid $($o.ProcessId): $($o.CommandLine)" }
    }
    $trayNote = Show-Tray
    Write-Result "OK - $before -> $newVersion$wslNote$trayNote"
    exit 0
} catch {
    [UpdateRalphyWatchdog]::Disarm()
    Write-LogEntry "ERROR: $($_.Exception.Message)"
    Write-LogEntry $_.ScriptStackTrace
    $info = Read-PidFile $Store
    if ($info.Pid -and (Get-Process -Id $info.Pid -ErrorAction SilentlyContinue)) {
        Write-Result "FAILED - stopped on an error; the daemon pid $($info.Pid) still runs ($(Get-Version $Bin))"
        exit 1
    }
    Write-Result "DOWN - stopped on an error and no daemon runs. Start the previous version with: $Self -Rollback"
    exit 2
} finally {
    Remove-Item -LiteralPath $lock -Force -ErrorAction SilentlyContinue
}
