# 默认快速打包 Windows 程序，加 --optimized 使用最优化发布配置。
$ErrorActionPreference = "Stop"

$BuildMode = "fast"
$SelectedMode = $null
foreach ($Argument in $args) {
    switch ($Argument) {
        "--fast" { $RequestedMode = "fast" }
        "--optimized" { $RequestedMode = "optimized" }
        { $_ -in "-h", "--help" } {
            Write-Output "Usage: ./scripts/package_windows.ps1 [--fast | --optimized]"
            Write-Output "Default: --fast (incremental, opt-level=1, LTO off)"
            Write-Output "--optimized: release (opt-level=3, fat LTO, codegen-units=1)"
            exit 0
        }
        default { throw "Unknown argument: $Argument" }
    }
    if ($SelectedMode -and $SelectedMode -ne $RequestedMode) {
        throw "--fast and --optimized cannot be combined"
    }
    $SelectedMode = $RequestedMode
    $BuildMode = $RequestedMode
}
$BuildProfile = if ($BuildMode -eq "optimized") { "release" } else { "package-fast" }
Write-Output "build mode: $BuildMode (Cargo profile: $BuildProfile)"

$BinName = "oif.exe"
$CargoBin = if ($env:CARGO) { $env:CARGO } else { "cargo" }
$RootDir = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$DistDir = Join-Path $RootDir "dist\open-infinifactory-windows"
$TargetArgs = @()
$Target = if ($env:TARGET) { $env:TARGET } else { $env:CARGO_BUILD_TARGET }
$TargetRoot = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
if (-not [System.IO.Path]::IsPathRooted($TargetRoot)) {
    $TargetRoot = Join-Path $RootDir $TargetRoot
}
$BuildDir = Join-Path $TargetRoot $BuildProfile

if ($Target) {
    $TargetArgs = @("--target", $Target)
    $BuildDir = Join-Path (Join-Path $TargetRoot $Target) $BuildProfile
}

Push-Location $RootDir
try {
    & $CargoBin build --locked --profile $BuildProfile @TargetArgs -p open_infinifactory --bin oif
    if ($LASTEXITCODE -ne 0) {
        throw "Cargo build failed with exit code $LASTEXITCODE"
    }

    if (Test-Path $DistDir) {
        Remove-Item -Recurse -Force $DistDir
    }
    New-Item -ItemType Directory -Force $DistDir | Out-Null

    Copy-Item (Join-Path $BuildDir $BinName) (Join-Path $DistDir $BinName)
    & python (Join-Path $RootDir "scripts/package_assets.py") copy (Join-Path $RootDir "assets") (Join-Path $DistDir "assets")
    if ($LASTEXITCODE -ne 0) {
        throw "Asset packaging failed with exit code $LASTEXITCODE"
    }

    Write-Output $DistDir
}
finally {
    Pop-Location
}
