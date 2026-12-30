<#
.SYNOPSIS
  Compila o Scriba e monta o zip portátil e o instalador do Windows em -OutDir.

.DESCRIPTION
  A versão vem do próprio executável (`scriba.exe --version`). Sem o Inno Setup
  6 só o zip é feito, a não ser com -RequireInstaller.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File packaging/windows/package.ps1
#>
[CmdletBinding()]
param(
    [string]$OutDir,
    # Um scriba.exe já compilado; sem isso, `cargo build --release`.
    [string]$Binary,
    [switch]$RequireInstaller
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
# Dentro de target/, que o git já ignora.
if (-not $OutDir) { $OutDir = Join-Path $root 'target\dist' }
$OutDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutDir)

if (-not $Binary) {
    $flags = $env:RUSTFLAGS
    $engine = $env:TRANSCRIBE_CMAKE_ARGS
    Push-Location $root
    try {
        # O runtime do C vai dentro do executável: o Windows não traz o
        # VCRUNTIME140.dll, e o pacote e a atualização são esse arquivo só.
        $env:RUSTFLAGS = "$flags -C target-feature=+crt-static".Trim()
        # O CMake do motor de transcrição não segue a opção acima; as outras
        # opções dele são as do .cargo/config.toml.
        $options = Select-String -Path '.cargo\config.toml' -Pattern '^TRANSCRIBE_CMAKE_ARGS = "(.+)"$'
        if (-not $options) { throw 'não achei TRANSCRIBE_CMAKE_ARGS no .cargo\config.toml' }
        $env:TRANSCRIBE_CMAKE_ARGS = $options.Matches[0].Groups[1].Value + ' -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded'
        cargo build --release --locked -p scriba-app
        if ($LASTEXITCODE -ne 0) { throw "cargo build falhou ($LASTEXITCODE)" }
    } finally {
        $env:RUSTFLAGS = $flags
        $env:TRANSCRIBE_CMAKE_ARGS = $engine
        Pop-Location
    }
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
    $Binary = Join-Path $target 'release\scriba.exe'
}

# Um executável que ainda pede a DLL não abre num Windows sem o redistribuível.
$image = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $Binary).Path))
if ($image -match '(VCRUNTIME|MSVCP)\d+(_\d+)?\.dll') {
    $problem = "o executável depende de $($Matches[0]): compile com -C target-feature=+crt-static"
    if ($RequireInstaller) { throw $problem }
    Write-Warning $problem
}

# A saída redirecionada faz o PowerShell esperar um programa sem console.
$line = & $Binary --version | Select-Object -First 1
if ($line -notmatch '^scriba (\S+)$') { throw "versão inesperada: '$line'" }
$version = $Matches[1]

$name = "scriba-$version-windows-x64"
$stage = Join-Path $OutDir "stage\$name"
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item -LiteralPath $Binary -Destination (Join-Path $stage 'scriba.exe')
foreach ($file in 'LICENSE', 'THIRD-PARTY-NOTICES.txt') {
    Copy-Item -LiteralPath (Join-Path $root $file) -Destination $stage
}
[IO.File]::WriteAllText((Join-Path $stage 'VERSION'), "$version`n")

# Não usar Compress-Archive: no Windows PowerShell 5.1 ele grava "\" nos nomes e
# o atualizador procura "<raiz>/scriba.exe".
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$zip = Join-Path $OutDir "$name.zip"
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
$archive = [IO.Compression.ZipFile]::Open($zip, 'Create')
try {
    foreach ($file in 'scriba.exe', 'VERSION', 'LICENSE', 'THIRD-PARTY-NOTICES.txt') {
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $archive, (Join-Path $stage $file), "$name/$file", 'Optimal') | Out-Null
    }
} finally {
    $archive.Dispose()
}
Write-Output $zip

$iscc = @(
    (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1

if (-not $iscc) {
    if ($RequireInstaller) { throw 'Inno Setup 6 (ISCC.exe) não encontrado' }
    Write-Warning 'Inno Setup 6 não encontrado: só o zip portátil foi feito.'
    return
}
& $iscc /Q "/DVersion=$version" "/DSource=$stage" "/DOutput=$OutDir" (Join-Path $PSScriptRoot 'scriba.iss')
if ($LASTEXITCODE -ne 0) { throw "ISCC falhou ($LASTEXITCODE)" }
Write-Output (Join-Path $OutDir "$name-setup.exe")
