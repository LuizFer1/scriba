<#
.SYNOPSIS
  Teste rápido do `scriba transcribe` num executável de release.

.DESCRIPTION
  Pede a transcrição de um áudio curto com um modelo que não existe e espera, em
  até 20 s, a queixa do motor sobre o modelo: ele abriu e respondeu. Sem os
  recursos do processador, a resposta certa é "machine". Sai com 1 em qualquer
  outra.
#>
param([Parameter(Mandatory)][string]$Exe)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$audio = Join-Path $root 'crates\plugins\audio\tests\fixtures\tone.wav'
$job = @{ audio = $audio; model = (Join-Path $root 'modelo-que-nao-existe.gguf'); language = 'pt'; clean = $false }

$info = New-Object Diagnostics.ProcessStartInfo
$info.FileName = (Resolve-Path -LiteralPath $Exe).Path
$info.Arguments = 'transcribe'
$info.UseShellExecute = $false
$info.RedirectStandardInput = $true
$info.RedirectStandardOutput = $true
$info.CreateNoWindow = $true

# Num console em UTF-8, como o do GitHub, o PowerShell 5.1 poria um BOM antes do
# pedido, e o motor não o leria.
$before = [Console]::InputEncoding
[Console]::InputEncoding = New-Object Text.UTF8Encoding $false
$process = [Diagnostics.Process]::Start($info)
try {
    # A entrada fica aberta: fechada, o processo entende que ninguém quer mais.
    $bytes = [Text.Encoding]::UTF8.GetBytes((ConvertTo-Json $job -Compress) + "`n")
    $process.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
    $process.StandardInput.BaseStream.Flush()
    $read = $process.StandardOutput.ReadToEndAsync()
    if (-not $read.Wait(20000)) { throw 'sem resposta em 20 s' }
    if ($read.Result -notmatch '^\{"failed":(\{"model":|"machine")') { throw "resposta inesperada: '$($read.Result)'" }
    Write-Output "transcribe-smoke: ok ($($read.Result.Trim()))"
} catch {
    Write-Error "transcribe-smoke: $_"
    exit 1
} finally {
    [Console]::InputEncoding = $before
    if (-not $process.HasExited) { $process.Kill() }
}
