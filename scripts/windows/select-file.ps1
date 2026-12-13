# Automate the native Open/Save dialog of this test's installed process only.
param(
    [Parameter(Mandatory)][int]$ProcessId,
    [Parameter(Mandatory)][string]$FilePath
)
$ErrorActionPreference = 'Stop'
if ($env:SV_TEST_RUNNER -ne 'github-hosted' -or
    (Get-Process -Id $ProcessId).Path -ne (Join-Path $env:LOCALAPPDATA 'Secret Vault/secret-vault.exe')) {
    throw 'Expected the installed test application on a disposable runner.'
}
if (![IO.Path]::IsPathFullyQualified($FilePath)) { throw 'An absolute fixture path is required.' }

# Use the standard filename combo and OK button, independent of display language.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class VaultPicker {
    delegate bool Visit(IntPtr hwnd, IntPtr arg);
    [DllImport("user32.dll")] static extern bool EnumWindows(Visit visit, IntPtr arg);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr hwnd, Visit visit, IntPtr arg);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder value, int count);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr hwnd, int id);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr arg, string text, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr arg, IntPtr data);
    static string Class(IntPtr hwnd) {
        var name = new StringBuilder(128);
        GetClassName(hwnd, name, name.Capacity);
        return name.ToString();
    }
    public static bool Choose(uint pid, string path) {
        IntPtr dialog = IntPtr.Zero;
        EnumWindows((w, _) => {
            uint owner;
            GetWindowThreadProcessId(w, out owner);
            if (owner == pid && IsWindowVisible(w) && Class(w) == "#32770") dialog = w;
            return dialog == IntPtr.Zero;
        }, IntPtr.Zero);
        if (dialog == IntPtr.Zero) return false;
        var ok = GetDlgItem(dialog, 1);
        if (ok == IntPtr.Zero) return false;
        IntPtr input = IntPtr.Zero;
        EnumChildWindows(dialog, (w, _) => {
            if (IsWindowVisible(w) && Class(w) == "Edit" && GetDlgCtrlID(w) == 1001)
                input = w;
            return input == IntPtr.Zero;
        }, IntPtr.Zero);
        if (input == IntPtr.Zero) return false;
        IntPtr result;
        if (SendMessageTimeout(input, 0x000C, IntPtr.Zero, path, 2, 3000, out result) == IntPtr.Zero || result == IntPtr.Zero)
            return false;
        return PostMessage(ok, 0x00F5, IntPtr.Zero, IntPtr.Zero);
    }
}
'@
$deadline = [DateTime]::UtcNow.AddSeconds(25)
while ([DateTime]::UtcNow -lt $deadline) {
    if ([VaultPicker]::Choose($ProcessId, $FilePath)) { return }
    Start-Sleep -Milliseconds 250
}
throw 'Timed out waiting for a native Secret Vault file picker.'
