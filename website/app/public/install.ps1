# deew installer for Windows (Windows PowerShell 5.1 and PowerShell 7).
#
#   irm https://deew.app/install.ps1 | iex
#
# Always installs the CLI (deew.exe). Asks whether to also install the GUI
# and the Web UI, as one question (without a console for questions only the CLI is installed,
# unless an option below says otherwise).
#
# Downloads the latest GitHub release and verifies the SHA-256 of every file.
# While it works it shows "Installing deew X..." with cycling dots (only on a
# real console; redirected output gets the line once).
# Installs into %LOCALAPPDATA%\Programs\deew and adds that folder to the user
# PATH (the machine PATH is never touched). An existing install is
# overwritten (update); config.toml and other files there are not touched.
#
# Options. With "irm | iex" use the environment variables (set them first,
# e.g.  $env:DEEW_INSTALL_ALL = 1 ); run as a file, use the parameters:
#   -All      DEEW_INSTALL_ALL=1       CLI + GUI + Web UI, no questions
#   -Gui      DEEW_INSTALL_GUI=1       also install the GUI, no questions
#   -Web      DEEW_INSTALL_WEB=1       also install the Web UI, no questions
#   -NoPath   DEEW_NO_PATH=1           do not change the user PATH
#   -NoShortcut DEEW_NO_SHORTCUT=1     never create the Desktop and Start Menu shortcuts
#   -Dir DIR  DEEW_INSTALL_DIR=DIR     install into DIR (for testing)
#
# Example:  .\install.ps1 -All -NoPath -Dir C:\temp\deew

param(
    [switch]$All,
    [switch]$Gui,
    [switch]$Web,
    [switch]$NoPath,
    [switch]$NoShortcut,
    [string]$Dir
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # the progress bar makes downloads very slow in 5.1
try { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 } catch { }

$Repo = 'pcrlnd/deew'
$Api = "https://api.github.com/repos/$Repo/releases/latest"
$InstallDoc = "https://github.com/$Repo/blob/main/install_build.md"

# ---- helpers (pure logic is kept in functions so it can be tested) ----------

function Test-EnvFlag([string]$Name) {
    $v = [Environment]::GetEnvironmentVariable($Name)
    if (-not $v) { return $false }
    return @('1', 'true', 'yes', 'y', 'on') -contains $v.Trim().ToLowerInvariant()
}

function Format-PathEntry([string]$Entry) {
    # expand %VARS%, trim spaces, quotes and trailing backslashes
    $e = [Environment]::ExpandEnvironmentVariables($Entry.Trim()).Trim('"')
    return $e.TrimEnd('\')
}

# Returns the new PATH string with $InstallDir added, or $null when it is
# already there (case-insensitive, trailing backslashes ignored).
function Get-PathWithDir([string]$CurrentPath, [string]$InstallDir) {
    $want = Format-PathEntry $InstallDir
    $entries = @()
    if ($CurrentPath) { $entries = @($CurrentPath.Split(';') | Where-Object { $_.Trim() -ne '' }) }
    foreach ($e in $entries) {
        if ((Format-PathEntry $e) -ieq $want) { return $null }
    }
    $base = ''
    if ($CurrentPath) { $base = $CurrentPath.TrimEnd(';') }
    if ($base) { return $base + ';' + $InstallDir.TrimEnd('\') }
    return $InstallDir.TrimEnd('\')
}

# Adds $InstallDir to the PATH value stored under the registry key $KeyPath
# (the user environment key). Reads the raw value so %VAR% entries stay
# unexpanded, and keeps REG_EXPAND_SZ. Returns $true when it changed it.
function Add-DirToRegistryPath([string]$KeyPath, [string]$InstallDir) {
    $raw = ''
    $kind = $null
    if (Test-Path -LiteralPath $KeyPath) {
        $key = Get-Item -LiteralPath $KeyPath
        $raw = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        try { $kind = $key.GetValueKind('Path') } catch { $kind = $null }
    } else {
        New-Item -Path $KeyPath -Force | Out-Null
    }
    $new = Get-PathWithDir $raw $InstallDir
    if ($null -eq $new) { return $false }
    $type = 'ExpandString'
    if ($kind -eq [Microsoft.Win32.RegistryValueKind]::String -and $new -notmatch '%') { $type = 'String' }
    Set-ItemProperty -LiteralPath $KeyPath -Name 'Path' -Value $new -Type $type
    return $true
}

# Tells running programs (Explorer) that the environment changed. Each call
# sends WM_SETTINGCHANGE.
function Send-EnvironmentChange {
    [Environment]::SetEnvironmentVariable('DEEW_INSTALL_REFRESH', '1', 'User')
    [Environment]::SetEnvironmentVariable('DEEW_INSTALL_REFRESH', $null, 'User')
}

function New-DeewShortcut([string]$LinkPath, [string]$Target, [string]$WorkDir) {
    $sh = New-Object -ComObject WScript.Shell
    $lnk = $sh.CreateShortcut($LinkPath)
    $lnk.TargetPath = $Target
    $lnk.WorkingDirectory = $WorkDir
    $lnk.Save()
}

# Used only to load the functions above for testing.
if (Test-EnvFlag 'DEEW_TEST_LIB') { return }

# ---- colors: same palette as deew (none with NO_COLOR or redirected output) --
# bold cyan = deew/commands, bold yellow = file names and paths, green = success,
# dark gray = details, white on red = ERROR.
$script:Esc = [string][char]27
$script:UseColor = $false
$script:UseAnsi = $false
try {
    if (-not [Environment]::GetEnvironmentVariable('NO_COLOR') -and -not [Console]::IsOutputRedirected) {
        $script:UseColor = $true
        if ($PSVersionTable.PSVersion.Major -ge 6 -or $Host.UI.SupportsVirtualTerminal) { $script:UseAnsi = $true }
    }
} catch { }

# Segments are @(text, style) pairs; styles: plain, cyan, bold-cyan, yellow,
# bold-yellow, bold-magenta, red, green, gray, error.
function Get-Ansi([string]$Style) {
    $e = $script:Esc
    switch ($Style) {
        'cyan'        { return "$e[1;36m" }
        'bold-cyan'   { return "$e[1;36m" }
        'yellow'      { return "$e[33m" }
        'bold-yellow' { return "$e[1;33m" }
        'bold-magenta' { return "$e[1;35m" }
        'red'         { return "$e[31m" }
        'green'       { return "$e[32m" }
        'gray'        { return "$e[38;5;240m" }
        'error'       { return "$e[38;5;231;41m" }
        default       { return '' }
    }
}

function Write-Segments($Segments, [switch]$NoNewline) {
    foreach ($seg in $Segments) {
        $text = [string]$seg[0]
        $style = [string]$seg[1]
        if ($text -eq '') { continue }
        if (-not $script:UseColor -or $style -eq 'plain') {
            Write-Host $text -NoNewline
        } elseif ($script:UseAnsi) {
            Write-Host ((Get-Ansi $style) + $text + $script:Esc + '[0m') -NoNewline
        } else {
            switch ($style) {
                'cyan'        { Write-Host $text -NoNewline -ForegroundColor Cyan }
                'bold-cyan'   { Write-Host $text -NoNewline -ForegroundColor Cyan }
                'yellow'      { Write-Host $text -NoNewline -ForegroundColor Yellow }
                'bold-yellow' { Write-Host $text -NoNewline -ForegroundColor Yellow }
                'bold-magenta' { Write-Host $text -NoNewline -ForegroundColor Magenta }
                'red'         { Write-Host $text -NoNewline -ForegroundColor Red }
                'green'       { Write-Host $text -NoNewline -ForegroundColor Green }
                'gray'        { Write-Host $text -NoNewline -ForegroundColor DarkGray }
                'error'       { Write-Host $text -NoNewline -ForegroundColor White -BackgroundColor DarkRed }
                default       { Write-Host $text -NoNewline }
            }
        }
    }
    if (-not $NoNewline) { Write-Host '' }
}

# "Installing deew X..." line with cycling dots. Animated only on a console
# (rewritten with a carriage return); otherwise printed once.
$script:SpinOpen = $false
$script:SpinTag = ''
$script:SpinN = 3
$script:SpinWatch = $null

function Write-Spin([int]$N) {
    $dots = ('.' * $N).PadRight(3)
    Write-Segments @(@("`r", 'plain'), @('Installing ', 'plain'), @($script:SpinTag, 'bold-cyan'), @($dots, 'plain')) -NoNewline
}

function Start-Spin([string]$Tag) {
    $script:SpinTag = $Tag
    if ($script:UseColor) {
        $script:SpinOpen = $true
        $script:SpinN = 1
        $script:SpinWatch = [Diagnostics.Stopwatch]::StartNew()
        Write-Spin 1
    } else {
        Write-Segments @(@('Installing ', 'plain'), @($Tag, 'bold-cyan'), @('...', 'plain'))
    }
}

# advance the dots when enough time has passed
function Step-Spin {
    if (-not $script:SpinOpen) { return }
    if ($script:SpinWatch.ElapsedMilliseconds -lt 330) { return }
    $script:SpinWatch.Restart()
    $script:SpinN = ($script:SpinN % 3) + 1
    Write-Spin $script:SpinN
}

function Stop-Spin {
    if (-not $script:SpinOpen) { return }
    Write-Spin 3
    Write-Host ''
    $script:SpinOpen = $false
}

# Downloads $Url to $File without blocking the dots.
function Get-FileWithSpin([string]$Url, [string]$File) {
    Add-Type -AssemblyName System.Net.Http
    $client = New-Object System.Net.Http.HttpClient
    try {
        $client.Timeout = [TimeSpan]::FromMinutes(30)
        [void]$client.DefaultRequestHeaders.TryAddWithoutValidation('User-Agent', 'deew-installer')
        $task = $client.GetByteArrayAsync($Url)
        try {
            while (-not $task.Wait(100)) { Step-Spin }
            $bytes = $task.Result
        } catch {
            $ex = $_.Exception
            while ($ex.InnerException -and ($ex -is [AggregateException] -or $ex -is [System.Management.Automation.MethodInvocationException])) { $ex = $ex.InnerException }
            throw "Download failed: $Url ($($ex.Message))"
        }
        [IO.File]::WriteAllBytes($File, $bytes)
    } finally {
        $client.Dispose()
    }
}

# Like deew: "Question [y/n]: ", no default, asks again until y/yes or n/no.
# $Question is a list of segments (see Write-Segments).
function Read-YesNo($Question) {
    while ($true) {
        Write-Segments (@($Question) + @(@(' ', 'plain'), @('[y/n]', 'bold-magenta'), @(': ', 'plain'))) -NoNewline
        $a = [Console]::ReadLine()
        if ($null -eq $a) { Write-Host ''; throw 'No answer (input closed).' }
        if ($a -match '^\s*(y|yes)\s*$') { return $true }
        if ($a -match '^\s*(n|no)\s*$') { return $false }
        Write-Segments @(, @('Please enter Y or N', 'red'))
    }
}

# deew logo 1 (src/data.rs LOGOS[0]) rendered to ANSI by deew's own renderer,
# base64 of the UTF-8 bytes; regenerate if the logo changes. Printed like deew
# does: only with color, no width check; only on the ANSI path.
$script:LogoB64 = 'ICAgICAgICAgICAgICAgICAbWzBtG1szODs1OzIzMW3ilqAgICAgICAgICAgIBtbMG0bWzBtG1szODs1OzE1OW3iloQgICAgICAgG1swbRtbMG0bWzM4OzU7MjI5beKWhOKWhOKWhOKWhOKWhCAgICAgICAgICAgICAbWzBtG1swbRtbMzg7NTsyMzFt4pagG1swbQogICAgICAgICAgICAgIBtbMG0bWzM4OzU7MjEzbeKWgCAgICAg4paEICAgICAgICAgICAgG1swbRtbMG0bWzM4OzU7MjI3beKWhBtbMG0bWzBtG1szODs1OzIyODs0ODs1OzIyN23iloDiloDiloDiloDiloDiloDiloDiloDiloDiloAbWzBtG1swbRtbMzg7NTsyMjdt4paE4paEICAgICAgICAgICAgG1swbRtbMG0bWzM4OzU7MjEzbeKWhBtbMG0KIBtbMG0bWzM4OzU7MTU5beKWoCAgICAgICAgIBtbMG0bWzBtG1szODs1OzIzMW3ilojilojiloggICAgICAgICAgICAgICAgIBtbMG0bWzBtG1szODs1OzIyMG3iloQbWzBtG1swbRtbMzg7NTsyMjY7NDg7NTsyMjBt4paA4paA4paA4paA4paA4paA4paA4paA4paA4paA4paA4paA4paA4paA4paAG1swbRtbMG0bWzM4OzU7MjIwbeKWhBtbMG0KICAgICAgICAgICAbWzBtG1szODs1OzE5NTs0ODs1OzE1OW3iloDiloDiloAbWzBtICAgICAgICAgICAgICAgIBtbMG0bWzM4OzU7MjE0beKWhOKWhOKWhOKWhOKWhOKWhOKWhOKWhOKWhOKWhOKWhOKWhOKWhOKWhOKWhOKWhOKWhOKWhOKWhCAgICAgICAgICAbWzBtG1swbRtbMzg7NTsyMTNt4paAG1swbQogICAgICAbWzBtG1szODs1OzExN23iloTiloTiloTiloTiloQbWzBtG1swbRtbMzg7NTsxMjM7NDg7NTsxMTdt4paA4paA4paAG1swbSAgICAgG1swbRtbMzg7NTsxMTdt4paE4paE4paE4paE4paEICAgICAgG1swbRtbMG0bWzM4OzU7MjA4beKWgCAbWzBtG1swbRtbMzg7NTsxMTdt4paE4paE4paE4paE4paEIBtbMG0bWzBtG1szODs1OzIwOG3iloDiloDiloAgG1swbRtbMG0bWzM4OzU7MTE3beKWhOKWhOKWhCAbWzBtG1swbRtbMzg7NTsyMDht4paA4paA4paAICAgICAbWzBtG1swbRtbMzg7NTsxMTdt4paE4paE4paEG1swbQogICAgG1swbRtbMzg7NTs2OW3iloQbWzBtG1swbRtbMzg7NTs3NTs0ODs1OzY5beKWgOKWgOKWgOKWgOKWgBtbMG0bWzBtG1szODs1Ozc1OzQ4OzU7MTk5beKWgOKWgOKWgOKWgBtbMG0bWzBtG1szODs1OzE5OW3iloTiloQgG1swbRtbMG0bWzM4OzU7Njlt4paEG1swbRtbMG0bWzM4OzU7NzU7NDg7NTs2OW3iloDiloDiloDiloDiloDiloDiloDiloAbWzBtICAgIBtbMG0bWzM4OzU7Njlt4paEG1swbRtbMG0bWzM4OzU7NzU7NDg7NTs2OW3iloDiloDiloDiloAbWzBtG1swbRtbMzg7NTs3NTs0ODs1OzE5OW3iloDiloDiloDiloAbWzBtG1swbRtbMzg7NTsxOTlt4paE4paEIBtbMG0bWzBtG1szODs1Ozc1OzQ4OzU7Njlt4paA4paA4paAG1swbSAbWzBtG1szODs1OzE5N23iloQgICAgICAgG1swbRtbMG0bWzM4OzU7NzU7NDg7NTs2OW3iloDiloDiloAbWzBtCiAgIBtbMG0bWzM4OzU7NjNt4paI4paIG1swbRtbMG0bWzM4OzU7NjM7NDg7NTsxOTlt4paAG1swbRtbMG0bWzM4OzU7MTk5beKWhOKWhOKWgOKWgCAbWzBtG1swbRtbMzg7NTs2M23ilojilojiloggIBtbMG0bWzBtG1szODs1OzE5OTs0ODs1OzYzbeKWgOKWgOKWgBtbMG0bWzBtG1szODs1OzE5OW3iloTiloQgICAbWzBtG1swbRtbMzg7NTs2M23ilpPilojiloggIOKWkxtbMG0bWzBtG1szODs1OzYzOzQ4OzU7MTk5beKWgOKWgBtbMG0bWzBtG1szODs1OzE5OW3iloTiloDiloAgIBtbMG0bWzBtG1szODs1OzYzbeKWk+KWiOKWiCAbWzBtG1swbRtbMzg7NTsxOTlt4paAG1swbRtbMG0bWzM4OzU7MTk5OzQ4OzU7NjNt4paA4paAG1swbRtbMG0bWzM4OzU7NjM7NDg7NTsxOTlt4paAG1swbRtbMG0bWzM4OzU7MTk5beKWhCAgG1swbRtbMG0bWzM4OzU7NjNt4paT4paI4paIICAg4paTG1swbRtbMG0bWzM4OzU7NjM7NDg7NTsxOTlt4paA4paAG1swbRtbMG0bWzM4OzU7MTk5beKWhOKWgOKWgBtbMG0KG1swbRtbMzg7NTsxOTlt4paE4paA4paAG1swbRtbMG0bWzM4OzU7MTk5OzQ4OzU7MTcxbeKWgOKWgBtbMG0bWzBtG1szODs1OzEzNTs0ODs1OzE3MW3iloAbWzBtICAgICAbWzBtG1szODs1OzEzNTs0ODs1OzE3MW3iloDiloDiloAbWzBtICAbWzBtG1szODs1OzEzNTs0ODs1OzE3MW3iloDiloDiloDiloDiloAbWzBtG1swbRtbMzg7NTsxOTk7NDg7NTsxNzFt4paA4paA4paAG1swbRtbMG0bWzM4OzU7MTk5beKWgOKWhOKWhOKWgOKWgBtbMG0bWzBtG1szODs1OzE5OTs0ODs1OzE3MW3iloAbWzBtG1swbRtbMzg7NTsxNzFt4paEG1swbRtbMG0bWzM4OzU7MTM1OzQ4OzU7MTcxbeKWgOKWgOKWgOKWgOKWgOKWgOKWgOKWgBtbMG0bWzBtG1szODs1OzEzNW3iloAgIBtbMG0bWzBtG1szODs1OzEzNTs0ODs1OzE3MW3iloDiloDiloAbWzBtIBtbMG0bWzM4OzU7MTYzbeKWgBtbMG0bWzBtG1szODs1OzE5OW3iloAbWzBtG1swbRtbMzg7NTsxOTk7NDg7NTsxNzFt4paAG1swbRtbMG0bWzM4OzU7MTk5beKWgOKWhOKWhOKWgOKWgBtbMG0bWzBtG1szODs1OzE5OTs0ODs1OzE3MW3iloAbWzBtG1swbRtbMzg7NTsxNzFt4paEG1swbRtbMG0bWzM4OzU7MTM1OzQ4OzU7MTcxbeKWgBtbMG0KICAgG1swbRtbMzg7NTsyMDdt4paAG1swbRtbMG0bWzM4OzU7MjA3OzQ4OzU7MjEzbeKWgOKWgOKWgBtbMG0bWzBtG1szODs1OzIxM23iloTiloTiloTiloQbWzBtG1swbRtbMzg7NTsyMDc7NDg7NTsyMTNt4paA4paA4paAG1swbSAgG1swbRtbMzg7NTsyMDdt4paAG1swbRtbMG0bWzM4OzU7MjA3OzQ4OzU7MjEzbeKWgOKWgOKWgBtbMG0bWzBtG1szODs1OzIxM23iloTiloTiloQgICAgICAbWzBtG1swbRtbMzg7NTsyMDdt4paAG1swbRtbMG0bWzM4OzU7MjA3OzQ4OzU7MjEzbeKWgOKWgOKWgBtbMG0bWzBtG1szODs1OzIxM23iloTiloTiloQgICAbWzBtG1swbRtbMzg7NTsxNjNt4paE4paEIBtbMG0bWzBtG1szODs1OzIwNzs0ODs1OzIxM23iloDiloDiloAbWzBtG1swbRtbMzg7NTsyMTNt4paE4paEG1swbRtbMG0bWzM4OzU7MjA3OzQ4OzU7MjEzbeKWgOKWgOKWgOKWgBtbMG0bWzBtG1szODs1OzIxM23iloTiloQbWzBtG1swbRtbMzg7NTsyMDc7NDg7NTsyMTNt4paA4paA4paAG1swbRtbMG0bWzM4OzU7MjA3beKWgBtbMG0KICAgICAbWzBtG1szODs1OzIyNW3iloAbWzBtG1swbRtbMzg7NTsyMjU7NDg7NTsyMzFt4paA4paA4paA4paA4paA4paA4paA4paAG1swbSAgICAbWzBtG1szODs1OzIyNW3iloAbWzBtG1swbRtbMzg7NTsyMjU7NDg7NTsyMzFt4paA4paA4paA4paA4paAG1swbRtbMG0bWzM4OzU7MjI1beKWgCAgICAgIOKWgBtbMG0bWzBtG1szODs1OzIyNTs0ODs1OzIzMW3iloDiloDiloDiloDiloAbWzBtG1swbRtbMzg7NTsyMjVt4paAICAgICDiloAbWzBtG1swbRtbMzg7NTsyMjU7NDg7NTsyMzFt4paA4paA4paA4paAG1swbRtbMG0bWzM4OzU7MjI1beKWgOKWgBtbMG0bWzBtG1szODs1OzIyNTs0ODs1OzIzMW3iloDiloDiloDiloAbWzBtG1swbRtbMzg7NTsyMjVt4paAG1swbQogICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgIBtbMG0bWzM4OzU7MjQxbXBjUhtbMG0KICAgICAbWzBtG1szODs1OzE0MW3iloDiloDiloDiloDiloDiloDiloDiloDiloAgICAg4paA4paA4paA4paA4paA4paA4paAICAgICAg4paA4paA4paA4paA4paA4paA4paAICAgICDiloDiloDiloDiloDiloDiloDiloDiloDiloDiloDiloDiloAbWzBtCiAgICAbWzBtG1szODs1Ozk4beKWgOKWgOKWgOKWgOKWgOKWgOKWgOKWgOKWgOKWgOKWgCAg4paA4paA4paA4paA4paA4paA4paAICAgICAg4paA4paA4paA4paA4paA4paA4paAICAgICAg4paA4paA4paA4paA4paA4paA4paA4paA4paA4paA4paA4paA4paA4paA4paAG1swbQobWzBtG1szODs1Ozk3beKWoCAbWzBtG1swbRtbMzg7NTs2MW3iloDiloDiloAgICAgIOKWgOKWgOKWgCAg4paA4paA4paA4paA4paAICAg4paA4paA4paAICDiloAg4paA4paA4paA4paA4paA4paA4paA4paA4paAICDiloDiloDiloAgICDiloDiloDiloAgICDiloAg4paAG1swbQogICAgICAbWzBtG1szODs1OzU1beKWkSDilpEg4paRIOKWkSDilpEgICAgIOKWkSDilpEg4paRIOKWkSAgICAg4paRIOKWkSDilpEg4paRICAgICDilpEgICAgICAgICAgIOKWkSAgG1swbRtbMG0bWzM4OzU7OTdt4pagG1swbQogG1swbRtbMzg7NTsyNTJtRCBPIEwgQiBZICAgRSBOIEMgTyBEIEkgTiBHICAgRSBOIEcgSSBOIEUgICBXIFIgQSBQIFAgRSBSG1swbRtbMG0K'

function Write-Logo {
    if (-not ($script:UseColor -and $script:UseAnsi)) { return }
    try {
        $logo = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($script:LogoB64))
        Write-Host $logo.TrimEnd("`n")
        Write-Host ''
    } catch { }
}

function Invoke-Install {
    Write-Logo

    # ---- options ------------------------------------------------------------
    $wantGui = $Gui.IsPresent
    $wantWeb = $Web.IsPresent
    $explicit = $Gui.IsPresent -or $Web.IsPresent -or $All.IsPresent
    if ($All.IsPresent -or (Test-EnvFlag 'DEEW_INSTALL_ALL')) { $wantGui = $true; $wantWeb = $true; $explicit = $true }
    if (Test-EnvFlag 'DEEW_INSTALL_GUI') { $wantGui = $true; $explicit = $true }
    if (Test-EnvFlag 'DEEW_INSTALL_WEB') { $wantWeb = $true; $explicit = $true }
    $skipPath = $NoPath.IsPresent -or (Test-EnvFlag 'DEEW_NO_PATH')
    $skipShortcut = $NoShortcut.IsPresent -or (Test-EnvFlag 'DEEW_NO_SHORTCUT')

    $installDir = $Dir
    if (-not $installDir) { $installDir = [Environment]::GetEnvironmentVariable('DEEW_INSTALL_DIR') }
    if (-not $installDir) {
        if (-not $env:LOCALAPPDATA) { throw 'LOCALAPPDATA is not set.' }
        $installDir = Join-Path $env:LOCALAPPDATA 'Programs\deew'
    }
    $installDir = [IO.Path]::GetFullPath($installDir)

    if (-not [Environment]::Is64BitOperatingSystem) { throw 'deew needs a 64-bit Windows.' }

    $canAsk = [Environment]::UserInteractive -and -not [Console]::IsInputRedirected
    if (-not $explicit) {
        if ($canAsk) {
            if (Read-YesNo @(@('Also install the ', 'plain'), @('GUI', 'bold-magenta'), @(' and the ', 'plain'), @('Web UI', 'bold-magenta'), @('?', 'plain'))) { $wantGui = $true; $wantWeb = $true }
        } else {
            Write-Segments @(@('No console for questions: installing the ', 'plain'), @('CLI', 'bold-cyan'), @(' only (use -All, -Gui or -Web for more).', 'plain'))
        }
    }

    # the Desktop and Start Menu shortcut question is asked now; the shortcut is made after the install
    $makeShortcut = $false
    if ($wantGui -and -not $skipShortcut) {
        if ($explicit) { $makeShortcut = $true }
        elseif ($canAsk) { $makeShortcut = Read-YesNo @(@('Create Desktop and Start Menu shortcuts for the ', 'plain'), @('GUI', 'bold-magenta'), @('?', 'plain')) }
    }

    # ---- release ------------------------------------------------------------
    $release = Invoke-RestMethod -Uri $Api -Headers @{ 'User-Agent' = 'deew-installer' } -UseBasicParsing
    $tag = $release.tag_name
    if (-not $tag) { throw 'Could not read the release version from the GitHub API (rate limited? try again later).' }
    Start-Spin "deew $tag"

    $names = @('deew.exe')
    if ($wantWeb) { $names += 'deew-web.exe' }
    if ($wantGui) { $names += 'deew-gui.exe' }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('deew-install-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp -Force | Out-Null
    try {
        # download and verify everything first, install afterwards
        foreach ($n in $names) {
            $asset = @($release.assets | Where-Object { $_.name -eq $n })[0]
            if (-not $asset) { throw "Release $tag has no asset named '$n'." }
            $digest = [string]$asset.digest
            if ($digest -notmatch '^sha256:([0-9a-fA-F]{64})$') { throw "Release $tag lists no SHA-256 digest for '$n'." }
            $want = $Matches[1]
            $file = Join-Path $tmp $n
            Get-FileWithSpin $asset.browser_download_url $file
            Step-Spin
            $got = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
            if ($got -ine $want) { throw "SHA-256 mismatch for $n (expected $want, got $got); nothing was installed from it." }
            Step-Spin
        }

        New-Item -ItemType Directory -Path $installDir -Force | Out-Null
        foreach ($n in $names) {
            $dest = Join-Path $installDir $n
            $part = $dest + '.new'
            Step-Spin
            try {
                Copy-Item -LiteralPath (Join-Path $tmp $n) -Destination $part -Force
                Move-Item -LiteralPath $part -Destination $dest -Force
            } catch {
                Remove-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
                throw "Could not write $dest. Is it running? Close deew and run the installer again. ($($_.Exception.Message))"
            }
        }
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }

    # ---- PATH ---------------------------------------------------------------
    $pathSegs = @()
    if ($skipPath) {
        $pathSegs = @(@('PATH', 'bold-yellow'), @(' left unchanged.', 'plain'))
    } else {
        if (Add-DirToRegistryPath 'HKCU:\Environment' $installDir) {
            Send-EnvironmentChange
            $pathSegs = @(@('Added ', 'plain'), @($installDir, 'bold-yellow'), @(' to the user ', 'plain'), @('PATH', 'bold-yellow'), @('. Open a new terminal to use it.', 'plain'))
        } else {
            $pathSegs = @(@($installDir, 'bold-yellow'), @(' is already on the user ', 'plain'), @('PATH', 'bold-yellow'), @('.', 'plain'))
        }
        $newSession = Get-PathWithDir $env:Path $installDir
        if ($null -ne $newSession) { $env:Path = $newSession }
    }

    # ---- shortcuts ----------------------------------------------------------
    if ($makeShortcut) {
        try {
            $desktop = [Environment]::GetFolderPath('Desktop')
            if ($desktop -and (Test-Path -LiteralPath $desktop)) {
                New-DeewShortcut (Join-Path $desktop 'deew-gui.lnk') (Join-Path $installDir 'deew-gui.exe') $installDir
            }
        } catch { }
        try {
            $programs = [Environment]::GetFolderPath('Programs')
            if ($programs) {
                if (-not (Test-Path -LiteralPath $programs)) { New-Item -ItemType Directory -Path $programs -Force | Out-Null }
                New-DeewShortcut (Join-Path $programs 'deew-gui.lnk') (Join-Path $installDir 'deew-gui.exe') $installDir
            }
        } catch { }
    }
    Stop-Spin

    # ---- summary ------------------------------------------------------------
    Write-Host ''
    Write-Segments @(, @('Installed:', 'green'))
    $fileSegs = @(, @('  Files:    ', 'gray'))
    for ($i = 0; $i -lt $names.Count; $i++) {
        if ($i -gt 0) { $fileSegs += , @(', ', 'plain') }
        $fileSegs += , @($names[$i], 'bold-yellow')
    }
    Write-Segments $fileSegs
    $comps = @(, @('CLI', 'bold-cyan'))
    if ($wantGui) { $comps += , @('GUI', 'bold-magenta') }
    if ($wantWeb) { $comps += , @('Web UI', 'bold-magenta') }
    $folderSegs = @(@('  Folder:   ', 'gray'), @($installDir, 'bold-yellow'), @(' (', 'plain'))
    for ($i = 0; $i -lt $comps.Count; $i++) {
        if ($i -gt 0) { $folderSegs += , @(', ', 'plain') }
        $folderSegs += , $comps[$i]
    }
    $folderSegs += , @(')', 'plain')
    Write-Segments $folderSegs
    Write-Segments (@(, @('  PATH:     ', 'gray')) + $pathSegs)
    Write-Host ''
    Write-Host 'Next steps:'
    Write-Segments @(@('  1. Download the tools (everything except DEE): ', 'plain'), @('deew -gt', 'bold-cyan'))
    Write-Host "  2. DEE must be installed separately: $InstallDoc"
    Write-Segments @(@('  Updating: ', 'plain'), @('deew -u', 'bold-cyan'))
    if ($wantWeb) { Write-Segments @(@('  ', 'plain'), @('Web UI', 'bold-magenta'), @(': ', 'plain'), @('deew-web', 'bold-cyan')) }
}

$isFile = [bool]$PSCommandPath
try {
    Invoke-Install
} catch {
    if ($script:SpinOpen) { Write-Host ''; $script:SpinOpen = $false }
    Write-Segments @(@('ERROR:', 'error'), @(" $($_.Exception.Message)", 'plain'))
    # never "exit" under iex: it would close the user's terminal
    if ($isFile) { exit 1 }
}
