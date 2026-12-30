# Dreamy build script. -Test runs the test suite first.
param([switch]$Test)

$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
try {
    if ($Test) {
        cargo test --release
        if ($LASTEXITCODE -ne 0) { throw "cargo test gagal" }
    }
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build gagal" }
    New-Item -ItemType Directory -Force -Path dist | Out-Null
    Copy-Item target\release\dreamy.exe dist\Dreamy.exe -Force
    Write-Host "OK: dist\Dreamy.exe"
}
finally {
    Pop-Location
}
