param([Parameter(Mandatory = $true)][string]$Version)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$stage = Join-Path "target" "anchorbell-$Version-windows-x64"
$bin = Join-Path $stage 'bin'
New-Item -ItemType Directory -Force $bin, release | Out-Null
$names = @('anchorbell_dashboard','anchorbell_live','anchorbell_simulation','anchorbell_backtest','anchorbell_simulation_batch','anchorbell_oos_select')
foreach ($name in $names) { Copy-Item "target/release/$name.exe" $bin -Force }
foreach ($path in (git ls-files -- config data)) {
    $destination = Join-Path $stage $path
    New-Item -ItemType Directory -Force (Split-Path $destination -Parent) | Out-Null
    Copy-Item $path $destination -Force
}
Copy-Item README.md, README.zh-CN.md, LICENSE, NOTICE, CHANGELOG.md, Start-AnchorBell-Dashboard.cmd -Destination $stage -Force
$zip = Join-Path "release" "anchorbell-$Version-windows-x64.zip"
Compress-Archive -Path "$stage/*" -DestinationPath $zip -CompressionLevel Optimal -Force
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText((Join-Path (Get-Location) "$zip.sha256"), "$hash  $([IO.Path]::GetFileName($zip))"+[Environment]::NewLine)
Write-Output "Packaged $zip"
