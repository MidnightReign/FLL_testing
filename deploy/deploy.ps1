<#
.SYNOPSIS
  Build, upload and install WaterWatch on the Lightsail server in one step.

.DESCRIPTION
  1. Runs the tests and builds a static Linux binary in WSL (deploy/build-linux.sh).
  2. Uploads the binary, install.sh, waterwatch.service and Caddyfile to ~/waterwatch-deploy/ on the server.
  3. Runs install.sh on the server: backs up the database, installs, health-checks
     (rolls back automatically if the new binary doesn't come up), refreshes the Caddy config.
  4. Confirms the server runs exactly the binary that was built and that https://<Domain>/healthz answers.

  Settings come from deploy/deploy.config.psd1 (git-ignored; copy deploy.config.example.psd1 to create it);
  parameters override them.

.EXAMPLE
  .\deploy\deploy.ps1                 # normal update
.EXAMPLE
  .\deploy\deploy.ps1 -SkipTests      # faster, skips cargo test
.EXAMPLE
  .\deploy\deploy.ps1 -Setup          # first install on a new server, or to change the web password
.EXAMPLE
  .\deploy\deploy.ps1 -Rollback       # put the previous binary back
#>
[CmdletBinding()]
param(
    [string]$Server,
    [string]$SshUser,
    [string]$KeyPath,
    [string]$Domain,
    [string]$WebLogin,
    [string]$WslDistro,
    [switch]$SkipTests,
    [switch]$SkipBuild,
    [switch]$Setup,
    [switch]$Rollback
)
$ErrorActionPreference = 'Stop'

$deployDir = $PSScriptRoot
$repoRoot  = Split-Path $deployDir -Parent
$configPath = Join-Path $deployDir 'deploy.config.psd1'
if (-not (Test-Path $configPath)) { throw 'No deploy\deploy.config.psd1. Copy deploy.config.example.psd1 to that name and fill in your values.' }
$config    = Import-PowerShellDataFile $configPath
foreach ($name in 'Server', 'SshUser', 'KeyPath', 'Domain', 'WebLogin', 'WslDistro') {
    if (-not (Get-Variable $name -ValueOnly)) { Set-Variable $name $config[$name] }
}
$KeyPath = $KeyPath -replace '^~', $HOME
if (-not (Test-Path $KeyPath)) { throw "SSH key not found: $KeyPath (set KeyPath in deploy\deploy.config.psd1)" }

$target  = "$SshUser@$Server"
$sshArgs = @('-i', $KeyPath, '-o', 'ConnectTimeout=15')
$stage   = 'waterwatch-deploy'   # folder in the server user's home

function Step($msg) { Write-Host "`n==> $msg" -ForegroundColor Cyan }
function Invoke-Native {
    param([string]$What, [scriptblock]$Cmd)
    & $Cmd
    if ($LASTEXITCODE -ne 0) { throw "$What failed (exit code $LASTEXITCODE)." }
}

if ($Rollback) {
    Step "Rolling back on $Server"
    Invoke-Native 'Rollback' { ssh @sshArgs $target "sudo bash ~/$stage/install.sh rollback" }
    exit 0
}

# --- 1. build ----------------------------------------------------------------
$binary = Join-Path $deployDir 'out\waterwatch'
if (-not $SkipBuild) {
    Step "Building Linux binary in WSL ($WslDistro)$(if ($SkipTests) { ', tests skipped' } else { ', with tests' })"
    $skip = if ($SkipTests) { '1' } else { '0' }
    Invoke-Native 'Build' { wsl.exe -d $WslDistro --cd $repoRoot -- env "SKIP_TESTS=$skip" bash deploy/build-linux.sh }
}
if (-not (Test-Path $binary)) { throw "No binary at $binary. Run without -SkipBuild." }
$localHash = (Get-FileHash $binary -Algorithm SHA256).Hash.ToLower()
Write-Host "Binary SHA-256: $localHash"

# --- 2. upload ---------------------------------------------------------------
Step "Uploading to ${target}:~/$stage/"
Invoke-Native 'Create staging folder' { ssh @sshArgs $target "mkdir -p ~/$stage" }
$files = @($binary) + ('install.sh', 'waterwatch.service', 'Caddyfile' | ForEach-Object { Join-Path $deployDir $_ })
Invoke-Native 'Upload' { scp @sshArgs @files "${target}:$stage/" }

# --- 3. install --------------------------------------------------------------
if ($Setup) {
    Step "Running setup for $Domain (you'll be asked for the web password for '$WebLogin')"
    Invoke-Native 'Setup' { ssh -t @sshArgs $target "sudo bash ~/$stage/install.sh setup $Domain $WebLogin" }
} else {
    Step 'Installing on server'
    Invoke-Native 'Install' { ssh @sshArgs $target "sudo bash ~/$stage/install.sh" }
}

# --- 4. verify ---------------------------------------------------------------
Step 'Verifying'
$remoteHash = (ssh @sshArgs $target 'sha256sum /opt/waterwatch/waterwatch').Split(' ')[0]
if ($remoteHash -ne $localHash) { throw "Server binary hash $remoteHash does not match the local build $localHash." }
Write-Host 'Server is running the binary just built.'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
try {
    $health = Invoke-RestMethod "https://$Domain/healthz" -TimeoutSec 30
    Write-Host "https://$Domain/healthz -> status=$($health.status) version=$($health.version)" -ForegroundColor Green
} catch {
    throw "Public health check failed for https://$Domain/healthz : $($_.Exception.Message)"
}
Write-Host "`nDeploy complete." -ForegroundColor Green
