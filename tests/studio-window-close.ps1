# Send Alt+F4 only to the supplied disposable Windows QA process.
param([Parameter(Mandatory)][int]$StudioProcessId)
$ErrorActionPreference = 'Stop'
$studio = Get-Process -Id $StudioProcessId
if ($studio.Path -notmatch '\\release-candidate\\(?:Aletheia|Sl-Envy-Studio)-\d+\.\d+\.\d+\.exe$' -or !$studio.MainWindowHandle) {
    throw 'A running Studio release candidate is required.'
}
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class StudioWindowCloseTest {
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool PostMessage(IntPtr handle, uint msg, IntPtr key, IntPtr state);
}
'@
# Retain a process handle so Windows can report the exit status even after close.
$null = $studio.Handle
# WM_SYSKEYDOWN, VK_F4, Alt context bit and F4 scan code.
if (![StudioWindowCloseTest]::PostMessage($studio.MainWindowHandle,0x0104,[IntPtr]0x73,[IntPtr]0x203e0001)) {
    throw 'Unable to dispatch the system key.'
}
if (!$studio.WaitForExit(6000)) { throw 'Studio remained open after Alt+F4.' }
if ($studio.ExitCode -ne 0) { throw "Studio exit code was $($studio.ExitCode)." }
