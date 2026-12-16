# Ascua — prueba automatizada del flujo NewWindowRequested (popups como pestañas).
#
# Lanza ascua.exe (debug), navega por la barra (Ctrl+L) a bench/popup-test.html,
# simula un click en el contenido (user gesture → window.open) y comprueba que
# la UI sigue viva: proceso Responding, CPU en reposo, título de ventana = página
# del popup. Imprime el engine.log con la traza del evento. Cierra Ascua al final.
#
# Uso (desde la raíz del repo, tras `cargo build`):
#   pwsh bench/popup-test.ps1                     # popup a otro sitio (example.com)
#   pwsh bench/popup-test.ps1 -Same               # popup al mismo sitio (file://)
#   pwsh bench/popup-test.ps1 -RendererLimit 1    # fuerza compartir renderer con el opener
#   pwsh bench/popup-test.ps1 -Clicks 2
#
# No toques teclado ni ratón mientras corre (~30 s).
param([int]$Clicks = 1, [string]$RendererLimit = '', [switch]$Same)
$ErrorActionPreference = 'SilentlyContinue'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName Microsoft.VisualBasic
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
"@
$root = Resolve-Path (Join-Path $PSScriptRoot '..')
$exe = Join-Path $root 'target\debug\ascua.exe'
$html = if ($Same) { 'popup-test-same.html' } else { 'popup-test.html' }
$page = 'file:///' + ((Join-Path $PSScriptRoot $html) -replace '\\', '/')
$log = "$env:APPDATA\ascua\logs\engine.log"

Get-Process ascua | Stop-Process -Force; Start-Sleep 2
if (Test-Path $log) { Remove-Item $log }
if ($RendererLimit) { $env:ASCUA_RENDERER_LIMIT = $RendererLimit } else { Remove-Item Env:ASCUA_RENDERER_LIMIT -ErrorAction SilentlyContinue }
"limit=$RendererLimit same=$Same"
$p = Start-Process -FilePath $exe -WorkingDirectory $root -PassThru
Start-Sleep 8
$p.Refresh()
"arranque: responding=$($p.Responding) title='$($p.MainWindowTitle)'"

[W]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
[Microsoft.VisualBasic.Interaction]::AppActivate($p.Id)
Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait("^l"); Start-Sleep -Milliseconds 600
[System.Windows.Forms.SendKeys]::SendWait($page); Start-Sleep -Milliseconds 400
[System.Windows.Forms.SendKeys]::SendWait("{ENTER}")
Start-Sleep 4
$p.Refresh()
"navegado: title='$($p.MainWindowTitle)'"

$r = New-Object W+RECT
[W]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
$cx = [int](($r.L + $r.R) / 2); $cy = [int](($r.T + $r.B) / 2) + 60
for ($i = 1; $i -le $Clicks; $i++) {
  [W]::SetCursorPos($cx, $cy) | Out-Null
  [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80
  [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  "click $i en ($cx,$cy)"
  Start-Sleep 5
  $p.Refresh()
  $cpu1 = $p.TotalProcessorTime.TotalSeconds; Start-Sleep 3; $p.Refresh(); $cpu2 = $p.TotalProcessorTime.TotalSeconds
  "  responding=$($p.Responding) cpu_3s=$([math]::Round($cpu2-$cpu1,1))s title='$($p.MainWindowTitle)' exited=$($p.HasExited)"
}
"--- engine.log ---"
if (Test-Path $log) { Get-Content $log } else { "(sin engine.log)" }
"--- procesos WebView2 de Ascua: " + @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match 'ascua\\webview2-data' }).Count
Get-Process ascua | Stop-Process -Force
"fin"
