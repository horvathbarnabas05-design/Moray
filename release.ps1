# Builds target\dist\moray-setup.exe. The compiler writes the paths of the sources into the
# program, and with them the name of the Windows user, so they are replaced here.
$ErrorActionPreference = 'Stop'
$flags = @("$env:USERPROFILE=~", "$PSScriptRoot=moray") | ForEach-Object { "'--remap-path-prefix=$_'" }
Push-Location $PSScriptRoot
cargo build --release --locked --target-dir target\dist-build --config "target.x86_64-pc-windows-msvc.rustflags=[$($flags -join ',')]"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
New-Item -ItemType Directory -Force target\dist | Out-Null
Copy-Item target\dist-build\release\moray.exe target\dist\moray-setup.exe
# Without the signature, Moray does not accept it as an update.
node sign.mjs target\dist\moray-setup.exe (Get-Item target\dist\moray-setup.exe).VersionInfo.ProductVersion
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Get-FileHash target\dist\moray-setup.exe | Format-List Hash, Path
Pop-Location
