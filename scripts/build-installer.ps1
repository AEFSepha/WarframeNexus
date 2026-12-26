param(
    [switch]$SkipBuild,
    [string]$Compiler = "$PSScriptRoot\..\.tools\inno\ISCC.exe",
    [string]$Runtime = '',
    [string]$Catalog = "$PSScriptRoot\..\target\release\data\nexus.sqlite3"
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
New-Item -ItemType Directory -Path (Join-Path $projectRoot '.local') -Force | Out-Null
if (-not (Test-Path -LiteralPath $Compiler)) { throw 'Inno Setup 7 compiler was not found. Pass -Compiler with the ISCC.exe path.' }
if (-not $Runtime) {
    $locator = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path -LiteralPath $locator) {
        $installation = & $locator -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($installation) {
            $candidate = Get-ChildItem -LiteralPath (Join-Path $installation 'VC\Redist\MSVC') -Directory | Sort-Object Name -Descending | Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'x64\Microsoft.VC143.CRT\vcruntime140.dll') } | Select-Object -First 1
            if ($candidate) { $Runtime = Join-Path $candidate.FullName 'x64\Microsoft.VC143.CRT' }
        }
    }
}
if (-not $Runtime -or -not (Test-Path -LiteralPath (Join-Path $Runtime 'vcruntime140.dll'))) { throw 'VC143 x64 Redistributable runtime directory is required. Pass -Runtime.' }
if (Test-Path -LiteralPath "$projectRoot\.tools\cargo\bin\cargo.exe") {
    $env:CARGO_HOME = "$projectRoot\.tools\cargo"
    $env:RUSTUP_HOME = "$projectRoot\.tools\rustup"
    $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
}
Push-Location -LiteralPath $projectRoot
try {
    if (-not $SkipBuild) {
        cargo build -p nexus-desktop --release --locked --no-default-features
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
    cargo metadata --locked --offline --format-version 1 --filter-platform x86_64-pc-windows-msvc > .local/package-metadata.json
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally { Pop-Location }
python (Join-Path $PSScriptRoot 'package-notices.py')
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python (Join-Path $PSScriptRoot 'installer-artwork.py')
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python (Join-Path $PSScriptRoot 'prepare-installer.py') --catalog $Catalog --runtime $Runtime
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$package = Get-Content -LiteralPath "$projectRoot\.local\installer-payload\package.json" -Raw | ConvertFrom-Json
# A small launcher without the embedded installation payload avoids a circular
# dependency. It shares the same Rust UI, with removal selected at build time.
$savedEngine = $env:NEXUS_SETUP_ENGINE
$savedUninstall = $env:NEXUS_UNINSTALL_ONLY
$savedFlags = $env:RUSTFLAGS
Push-Location -LiteralPath $projectRoot
try {
    $env:NEXUS_SETUP_ENGINE = $null
    $env:NEXUS_UNINSTALL_ONLY = '1'
    $env:RUSTFLAGS = '-C target-feature=+crt-static'
    cargo build -p nexus-installer --release --locked --offline --target-dir target/installer
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Copy-Item -LiteralPath "$projectRoot\target\installer\release\nexus-installer.exe" -Destination "$projectRoot\.local\installer-payload\nexus-uninstall.exe" -Force
    [System.IO.File]::WriteAllText("$projectRoot\.local\installer-payload\nexus-installation.id", '39B4D931-4C96-4C13-AF87-68D1860E4977')
    $package.files = @($package.files + @('nexus-uninstall.exe', 'nexus-installation.id') | Sort-Object -Unique)
    [System.IO.File]::WriteAllText("$projectRoot\.local\installer-payload\package.json", ($package | ConvertTo-Json -Depth 10))
} finally {
    $env:NEXUS_SETUP_ENGINE = $savedEngine
    $env:NEXUS_UNINSTALL_ONLY = $savedUninstall
    $env:RUSTFLAGS = $savedFlags
    Pop-Location
}
& $Compiler "/DAppVersion=$($package.version)" (Join-Path $projectRoot 'packaging\Nexus.iss')
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
# The bootstrap must run before VC Runtime is extracted. Link its CRT statically
# in a separate target directory, leaving the application's build cache intact.
$previousEngine = $env:NEXUS_SETUP_ENGINE
$previousFlags = $env:RUSTFLAGS
Push-Location -LiteralPath $projectRoot
try {
    $env:NEXUS_SETUP_ENGINE = "$projectRoot\.local\installer-engine\NexusEngine.exe"
    $env:RUSTFLAGS = '-C target-feature=+crt-static'
    cargo build -p nexus-installer --release --locked --offline --target-dir target/installer
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    $destination = "$projectRoot\dist\WarframeNexus-$($package.version)-Setup-x64.exe"
    New-Item -ItemType Directory -Path "$projectRoot\dist" -Force | Out-Null
    Copy-Item -LiteralPath "$projectRoot\target\installer\release\nexus-installer.exe" -Destination $destination -Force
    $hash = (Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash.ToLowerInvariant()
    [System.IO.File]::WriteAllText("$projectRoot\dist\SHA256SUMS.txt", "$hash  WarframeNexus-$($package.version)-Setup-x64.exe`n")
    Write-Output "Nexus Rust installer: $destination"
} finally {
    $env:NEXUS_SETUP_ENGINE = $previousEngine
    $env:RUSTFLAGS = $previousFlags
    Pop-Location
}
