param([ValidateSet('run', 'check', 'test', 'fmt', 'clippy', 'release')][string]$Action = 'run')
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $projectRoot
if (Test-Path -LiteralPath "$projectRoot\.tools\cargo\bin\cargo.exe") {
    $env:CARGO_HOME = "$projectRoot\.tools\cargo"
    $env:RUSTUP_HOME = "$projectRoot\.tools\rustup"
    $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'Install Rust Stable MSVC and Microsoft C++ Build Tools, then run this script again.'
}
switch ($Action) {
    run { cargo run -p nexus-desktop }
    check { cargo check --workspace --locked }
    test { cargo test --workspace --locked }
    fmt { cargo fmt --all -- --check }
    clippy { cargo clippy --workspace --all-targets --locked }
    release { cargo build --release --locked }
}
exit $LASTEXITCODE
