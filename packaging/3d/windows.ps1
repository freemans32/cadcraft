# cadcraft-3d-<version>-windows-x64.msi and -portable.zip in $env:DIST (default dist\release). Not signed: the fork has no certificate.
# Needs Rust (MSVC), the Windows SDK and WiX: dotnet tool install --global wix --version 5.0.2
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Version = if ($env:CADCRAFT_VERSION) { $env:CADCRAFT_VERSION } else { [regex]::Match((Get-Content -Raw "$Root\Cargo.toml"), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value }
$Dist = if ($env:DIST) { $env:DIST } else { "$Root\dist\release" }
$Target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$Root\target" }
$Triple = 'x86_64-pc-windows-msvc'
$env:CADCRAFT_BUILD_SHA = git -C $Root rev-parse HEAD
$env:CADCRAFT_BUILD_DATE = (Get-Date).ToUniversalTime().ToString('yyyy-MM-dd')
$env:CADCRAFT_REQUIRE_WINRES = '1'
# The C runtime inside: nothing else to install.
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
Push-Location $Root
cargo build --release --locked -p cadcraft -p cadcraft-cli --features 'cadcraft/3d,cadcraft-cli/3d' --target $Triple
Pop-Location
$Name = "cadcraft-3d-$Version-windows-x64"
$Stage = "$Target\windows-3d\$Name-portable"
Remove-Item -Recurse -Force "$Target\windows-3d" -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Stage, $Dist | Out-Null
Copy-Item "$Target\$Triple\release\cadcraft.exe", "$Target\$Triple\release\cadcraft-cli.exe" $Stage
Copy-Item "$Root\LICENSE-MIT", "$Root\LICENSE-APACHE", "$Root\NOTICE", "$Root\ATTRIBUTION.md" $Stage
Copy-Item "$Root\licenses\solidcore\NOTICE" "$Stage\NOTICE-solidcore"
if ($env:CRAFT_FONTS_DIR) {
  Get-ChildItem "$env:CRAFT_FONTS_DIR\fonts\*\OFL.txt" | ForEach-Object { Copy-Item $_ "$Stage\OFL-$($_.Directory.Name).txt" }
}
& "$Stage\cadcraft-cli.exe" --version
wix build "$PSScriptRoot\cadcraft-3d.wxs" -arch x64 -d "Version=$(($Version -split '-')[0])" -d "Stage=$Stage" -d "Icon=$Root\assets\app-icon-3d\cadcraft-3d.ico" -o "$Dist\$Name.msi"
Remove-Item "$Dist\*.wixpdb" -ErrorAction SilentlyContinue
# Only the zip is portable: this file makes the settings stay beside the program.
Set-Content "$Stage\portable.txt" 'CADCraft 3D portable mode: settings and logs are stored in CADCraftData beside the executable.'
Compress-Archive $Stage "$Dist\$Name-portable.zip" -Force
Get-ChildItem $Dist
