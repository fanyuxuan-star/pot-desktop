# Build and package the native app without copying any local history or user-defined plugins.
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
if (Test-Path "$repo\.tools\cargo\bin\cargo.exe") {
    $env:CARGO_HOME = "$repo\.tools\cargo"
    $env:RUSTUP_HOME = "$repo\.tools\rustup"
    $env:Path = "$env:CARGO_HOME\bin;$env:Path"
}
Push-Location $PSScriptRoot
try {
    cargo build --release --locked --bins
    if ($LASTEXITCODE) { throw 'build failed' }
    $app = "$repo\PotNative"
    $sample = "$app\plugins\glossary"
    $dist = "$repo\dist"
    New-Item -ItemType Directory -Path $sample,$dist -Force | Out-Null
    Copy-Item target\release\pot-native.exe,README.md,..\LICENSE $app
    Copy-Item target\release\glossary.exe,plugins\glossary\words.json,plugins\glossary\plugin.json $sample
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = "$dist\PotNative-0.1.0-windows-x64.zip"
    $stream = [IO.File]::Create($zip)
    try {
        $archive = [IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Create)
        try {
            foreach ($item in @("pot-native.exe","README.md","LICENSE","plugins/glossary/glossary.exe","plugins/glossary/plugin.json","plugins/glossary/words.json")) {
                [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive,"$app\$item","PotNative/$item") | Out-Null
            }
        } finally { $archive.Dispose() }
    } finally { $stream.Dispose() }
    Get-FileHash "$app\pot-native.exe",$zip
} finally { Pop-Location }
