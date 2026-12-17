<#
.SYNOPSIS
  Teste rápido do stdio do `scriba mcp` num executável de release (M10).

.DESCRIPTION
  Com `windows_subsystem = "windows"` o exe não tem console; este script confere
  que mesmo assim stdin/stdout funcionam: envia um initialize, espera uma linha
  de resposta com `protocolVersion` em até 10 s, fecha stdin e confere que o
  processo sai. Sai com 1 em qualquer falha.
#>
param([Parameter(Mandatory)][string]$Exe)

$ErrorActionPreference = 'Stop'
$config = Join-Path ([IO.Path]::GetTempPath()) "scriba-smoke-$([guid]::NewGuid())"
New-Item -ItemType Directory -Path $config | Out-Null

$info = New-Object Diagnostics.ProcessStartInfo
$info.FileName = (Resolve-Path -LiteralPath $Exe).Path
$info.Arguments = 'mcp'
$info.UseShellExecute = $false
$info.RedirectStandardInput = $true
$info.RedirectStandardOutput = $true
$info.CreateNoWindow = $true
$info.EnvironmentVariables['SCRIBA_CONFIG_DIR'] = $config

$initialize = '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"smoke","version":"1"}}}'
$process = [Diagnostics.Process]::Start($info)
try {
    # Bytes UTF-8 direto no stream: o StreamWriter do Windows PowerShell pode
    # escrever um BOM ou usar a página de código do console.
    $bytes = [Text.Encoding]::UTF8.GetBytes($initialize + "`n")
    $process.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
    $process.StandardInput.BaseStream.Flush()
    $read = $process.StandardOutput.ReadLineAsync()
    if (-not $read.Wait(10000)) { throw 'sem resposta ao initialize em 10 s' }
    if ($read.Result -notmatch 'protocolVersion') { throw "resposta sem protocolVersion: $($read.Result)" }
    $process.StandardInput.Close()
    if (-not $process.WaitForExit(10000)) { throw 'o processo não saiu ao fechar o stdin' }
    Write-Output 'mcp-smoke: ok'
} catch {
    Write-Error "mcp-smoke: $_"
    exit 1
} finally {
    if (-not $process.HasExited) { $process.Kill() }
    Remove-Item -LiteralPath $config -Recurse -Force -ErrorAction SilentlyContinue
}
