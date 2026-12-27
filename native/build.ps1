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
    $app = "$repo\.tools\release-027\Klang"
    $cache = "$repo\.tools\paddle"
    $paddle = "$app\plugins\paddle"
    New-Item -ItemType Directory -Force -Path $cache,$paddle | Out-Null
    $det="https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_det_onnx/resolve/e6f4fa85f00e168c862bc462aebca69eef9b3d3d/inference"
    $rec="https://huggingface.co/PaddlePaddle/en_PP-OCRv5_mobile_rec_onnx/resolve/3fafbc3b5dcf93dd72add9f48368be8a3a2cd33b/inference"
    $models=@(
        @("det.onnx","$det.onnx","a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d"),
        @("rec.onnx","$rec.onnx","b5f833dfc5d0eb71da397b4efa06ebeee9b431b690a47d6af40d77d8eabc557f"),
        @("rec.yml","$rec.yml","27e91d0582f40168aa218303c76e184bc78fa7a5d105aad0cfbad8458b441067")
    )
    foreach($asset in $models){
        $path=Join-Path $cache $asset[0]
        if(!(Test-Path $path)){
            curl.exe -fsSL --retry 2 $asset[1] -o "$path.partial"
            if($LASTEXITCODE -or (Get-FileHash "$path.partial").Hash -ne $asset[2]){throw "download failed: $path"}
            Move-Item -LiteralPath "$path.partial" -Destination $path
        }
        if((Get-FileHash $path).Hash -ne $asset[2]){throw "checksum mismatch: $path"}
        Copy-Item $path $paddle
    }
    Copy-Item target\release\paddle.exe,plugins\paddle\plugin.json,plugins\paddle\MODELS.txt,plugins\paddle\LICENSE-APACHE $paddle
    $sample = "$app\plugins\glossary"
    $dist = "$repo\dist"
    New-Item -ItemType Directory -Path $sample,$dist -Force | Out-Null
    Copy-Item target\release\klang.exe "$app\Klang.exe"
    Copy-Item README.md,..\LICENSE $app
    Copy-Item target\release\glossary.exe,plugins\glossary\words.json,plugins\glossary\plugin.json $sample
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = "$dist\Klang-0.2.7-windows-x64.zip"
    $stream = [IO.File]::Create($zip)
    try {
        $archive = [IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Create)
        try {
            foreach ($item in @("Klang.exe","README.md","LICENSE","plugins/glossary/glossary.exe","plugins/glossary/plugin.json","plugins/paddle/paddle.exe","plugins/paddle/rec.yml","plugins/paddle/rec.onnx","plugins/paddle/det.onnx","plugins/paddle/plugin.json","plugins/paddle/MODELS.txt","plugins/paddle/LICENSE-APACHE","plugins/glossary/words.json")) {
                [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive,"$app\$item","Klang/$item") | Out-Null
            }
        } finally { $archive.Dispose() }
    } finally { $stream.Dispose() }
    Get-FileHash "$app\Klang.exe",$zip
} finally { Pop-Location }
