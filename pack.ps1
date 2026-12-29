# Builds the game and packs it with all it needs to run: target\pack\MX-Raw-VERSION-windows.zip
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
function Test-Exit($what) { if ($LASTEXITCODE -ne 0) { throw "$what failed" } }

$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
$godot = $env:MX_RAW_GODOT
if (-not $godot) { $godot = Get-ChildItem '.\godot-4*\Godot*.exe', '..\godot-4*\Godot*.exe' -ErrorAction SilentlyContinue | Where-Object Name -notlike '*_console.exe' | Sort-Object FullName | Select-Object -Last 1 -ExpandProperty FullName }
if (-not $godot) { throw 'Godot 4.8 was not found' }

# built apart from the usual one, so that no folder of this computer is named in it
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { $env:PATH += ";$env:USERPROFILE\.cargo\bin" }
$old = $env:CARGO_ENCODED_RUSTFLAGS, $env:CARGO_TARGET_DIR
try {
    # these stand in for those in .cargo\config.toml, so its own is among them
    $env:CARGO_ENCODED_RUSTFLAGS = '-Ctarget-feature=+crt-static', "--remap-path-prefix=$env:USERPROFILE=~", "--remap-path-prefix=$PSScriptRoot=mx-raw" -join [char]31
    $env:CARGO_TARGET_DIR = "$PSScriptRoot\target\pack"
    cargo build --release --workspace --locked
    Test-Exit 'The build'
} finally { $env:CARGO_ENCODED_RUSTFLAGS, $env:CARGO_TARGET_DIR = $old }

$name = "MX-Raw-$version"
$to = "$PSScriptRoot\target\pack\$name"
if (Test-Path $to) { Remove-Item -Recurse -Force $to }
foreach ($d in 'game', 'target\release', 'godot-4.8', 'licences') { New-Item -ItemType Directory -Force "$to\$d" | Out-Null }
Copy-Item target\pack\release\mx-raw.exe $to
Copy-Item target\pack\release\mx_raw_godot.dll "$to\target\release"
Get-ChildItem game | Where-Object Name -ne '.godot' | Copy-Item -Destination "$to\game" -Recurse
Copy-Item $godot "$to\godot-4.8"
Copy-Item CHANGELOG.md $to
Copy-Item LICENSE "$to\licences\MX Raw.txt"
Copy-Item fonts\OFL.txt "$to\licences\Archivo font.txt"

# what those whose work is in it ask to be passed on
$utf8 = New-Object Text.UTF8Encoding $false
$meta = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
Test-Exit 'Listing the libraries'
$text = foreach ($p in $meta.packages | Where-Object source | Sort-Object name) {
    "==== $($p.name) $($p.version): $($p.license)"
    "By $($p.authors -join ', '). Source: https://crates.io/crates/$($p.name)/$($p.version)"
    Get-ChildItem (Split-Path $p.manifest_path) -File | Where-Object Name -match '^(licen[sc]e|copying|notice|unlicense)' | ForEach-Object { [IO.File]::ReadAllText($_.FullName) }
}
[IO.File]::WriteAllText("$to\licences\Rust libraries.txt", ($text -join "`r`n"), $utf8)
$ask = "$PSScriptRoot\target\pack\licence.gd"
$out = "$to\licences\Godot.txt".Replace('\', '/')
[IO.File]::WriteAllText($ask, @"
extends SceneTree
func _init():
	var f = FileAccess.open("$out", FileAccess.WRITE)
	f.store_string(Engine.get_license_text() + "\n\n")
	for c in Engine.get_copyright_info():
		f.store_string("==== " + c.name + "\n")
		for p in c.parts: f.store_string("\n".join(p.copyright) + "\nLicence: " + p.license + "\n")
	var all = Engine.get_license_info()
	for k in all: f.store_string("\n==== " + k + "\n" + all[k] + "\n")
	f.close()
	quit()
"@, $utf8)
Start-Process $godot -ArgumentList '--headless', '--script', "`"$ask`"" -Wait -WindowStyle Hidden
if (-not (Test-Path "$to\licences\Godot.txt")) { throw 'Godot did not give its licence' }

[IO.File]::WriteAllText("$to\Read me.txt", @"
MX Raw $version

1. Unpack this whole folder anywhere you like. Keep everything in it together.
2. Start mx-raw.exe. The first start takes a little longer.

It needs Windows, a graphics card with Direct3D 12, and MX Simulator installed
in its usual place. It reads the simulator's files and never changes them.
Windows may warn that it does not know the program: More info, Run anyway.

If it is slow, open the menu with Esc and choose Medium or Low under Graphics.
MX Raw is not made or supported by the makers of MX Simulator.
"@.Replace("`r", '').Replace("`n", "`r`n"), $utf8)

$zip = "$PSScriptRoot\target\pack\$name-windows.zip"
if (Test-Path $zip) { Remove-Item $zip }
& "$env:SystemRoot\System32\tar.exe" -a -c -f $zip -C "$PSScriptRoot\target\pack" $name
Test-Exit 'Packing'
Get-Item $zip | Select-Object FullName, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB) } }
