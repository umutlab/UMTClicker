# Release exe'yi derler, portable zip ve (Inno Setup varsa) kurulum paketini uretir.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$dist = Join-Path $root 'dist'
$cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
# Surum tek yerden gelir; program kendini bununla GitHub'daki etiketle karsilastirir.
$version = [regex]::Match((Get-Content (Join-Path $root 'crates\app\Cargo.toml') -Raw),
    '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value
if (-not $version) { throw 'Surum okunamadi' }
if (-not (Test-Path $cargo)) { $cargo = 'cargo' }

Push-Location $root
try {
    # Exe'ye derleyen kisinin kullanici adi ve klasorleri gomulmesin. --config ile
    # verilen dizi config.toml'dakine eklenir; RUSTFLAGS onu ezip CFG'yi kapatirdi.
    $remap = "target.x86_64-pc-windows-msvc.rustflags=['--remap-path-prefix=$env:USERPROFILE=~','--remap-path-prefix=$root=.']"
    & $cargo build --release --locked --config $remap
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
} finally {
    Pop-Location
}

New-Item -ItemType Directory -Force $dist | Out-Null
# Cargo adi kucuk harf ister; dagitilan dosya UMTClicker.exe'dir.
$exe = Join-Path $dist 'UMTClicker.exe'
$built = Join-Path $root 'target\release\umtclicker.exe'
$latin = [Text.Encoding]::GetEncoding(28591)
$text = $latin.GetString([IO.File]::ReadAllBytes($built))
# ASCII olmayan kullanici adlari icin UTF-8 ve UTF-16 olarak da aranir.
foreach ($encoding in [Text.Encoding]::UTF8, [Text.Encoding]::Unicode) {
    $needle = $latin.GetString($encoding.GetBytes($env:USERPROFILE))
    if ($text.IndexOf($needle, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        throw 'Exe kullanici klasorunu iceriyor; paketlenmedi.'
    }
}
Copy-Item -Force $built $exe
Compress-Archive -Force -DestinationPath (Join-Path $dist "UMTClicker-$version-portable.zip") `
    -Path $exe, (Join-Path $root 'LICENSE'), (Join-Path $root 'README.md')

$iscc = 7, 6 | ForEach-Object {
    "$env:ProgramFiles\Inno Setup $_\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup $_\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup $_\ISCC.exe"
} | Where-Object { Test-Path $_ } | Select-Object -First 1

if ($iscc) {
    & $iscc /Q "/DVersion=$version" (Join-Path $root 'installer\umtclicker.iss')
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed' }
} else {
    Write-Warning 'Inno Setup bulunamadi; yalnizca portable paket uretildi.'
}
Get-ChildItem $dist | Select-Object Name, Length
