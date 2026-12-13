# Automate only the installed test process's Windows Open / Save dialog.
param(
    [Parameter(Mandatory)][int]$ProcessId,
    [Parameter(Mandatory)][string]$FilePath
)
$ErrorActionPreference = 'Stop'
$expected = Join-Path $env:LOCALAPPDATA 'Secret Vault' 'secret-vault.exe'
if ($env:SV_TEST_RUNNER -ne 'github-hosted' -or (Get-Process -Id $ProcessId).Path -ne $expected) {
    Write-Output 'PICKER unexpected test process'
    throw 'Expected the installed test application on a disposable runner.'
}
if (![IO.Path]::IsPathFullyQualified($FilePath)) { throw 'An absolute fixture path is required.' }

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class VaultPicker {
    delegate bool Visit(IntPtr hwnd, IntPtr arg);
    [DllImport("user32.dll")] static extern bool EnumWindows(Visit visit, IntPtr arg);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr hwnd, Visit visit, IntPtr arg);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder value, int count);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr hwnd);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr hwnd);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr arg, string text, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll", EntryPoint="SendMessageTimeoutW", CharSet=CharSet.Unicode)] static extern IntPtr ReadText(IntPtr hwnd, uint msg, IntPtr arg, StringBuilder text, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr arg, IntPtr data);
    static string Class(IntPtr hwnd) {
        var name = new StringBuilder(128);
        GetClassName(hwnd, name, name.Capacity);
        return name.ToString();
    }
    public static string State = "waiting for dialog";
    public static bool Choose(uint pid, string path) {
        IntPtr dialog = IntPtr.Zero;
        EnumWindows((w, _) => {
            uint owner;
            GetWindowThreadProcessId(w, out owner);
            if (owner == pid && IsWindowVisible(w) && Class(w) == "#32770") dialog = w;
            return dialog == IntPtr.Zero;
        }, IntPtr.Zero);
        if (dialog == IntPtr.Zero) return false;

        // Modern shell dialogs nest the filename and OK controls under DirectUI.
        // Match control IDs and parent classes, never localized titles or the search bar.
        IntPtr input = IntPtr.Zero, ok = IntPtr.Zero;
        var ids = new StringBuilder();
        EnumChildWindows(dialog, (w, _) => {
            if (!IsWindowVisible(w)) return true;
            var id = GetDlgCtrlID(w);
            var cls = Class(w);
            if (cls == "Button") {
                ids.Append(" button ").Append(id);
                if (id == 1) ok = w;
            }
            if (cls == "Edit") {
                var parent = GetParent(w);
                var group = GetDlgCtrlID(parent);
                ids.Append(" edit ").Append(id).Append(" parent ").Append(group);
                if (group == 1148 || id == 1152 || (Class(parent) == "ComboBox" && id == 1001)) input = w;
            }
            return true;
        }, IntPtr.Zero);
        State = "controls" + ids;
        if (input == IntPtr.Zero || !IsWindowEnabled(input)) return false;
        // The Save dialog asynchronously populates its default filename on opening.
        Thread.Sleep(700);
        State = "set filename";
        IntPtr result;
        if (SendMessageTimeout(input, 0x000C, IntPtr.Zero, "", 2, 2000, out result) == IntPtr.Zero) return false;
        if (SendMessageTimeout(input, 0x00C2, IntPtr.Zero, path, 2, 2000, out result) == IntPtr.Zero) return false; // EM_REPLACESEL
        Thread.Sleep(350);
        var text = new StringBuilder(1024);
        if (ReadText(input, 0x000D, (IntPtr)text.Capacity, text, 2, 2000, out result) == IntPtr.Zero ||
            text.ToString() != path) return false; // WM_GETTEXT
        State = "confirm filename";
        if (ok != IntPtr.Zero && IsWindowEnabled(ok)) {
            PostMessage(ok, 0x00F5, IntPtr.Zero, IntPtr.Zero); // BM_CLICK
        } else {
            PostMessage(dialog, 0x0111, (IntPtr)1, ok); // WM_COMMAND / IDOK
        }
        for (var i = 0; i < 30; i++) {
            if (!IsWindowVisible(dialog)) return true;
            Thread.Sleep(100);
        }
        return false;
    }
}
'@
$deadline = [DateTime]::UtcNow.AddSeconds(20)
while ([DateTime]::UtcNow -lt $deadline) {
    if ([VaultPicker]::Choose($ProcessId, $FilePath)) { return }
    Start-Sleep -Milliseconds 250
}
Write-Output "PICKER $([VaultPicker]::State)"
throw 'Timed out waiting for the test file picker.'
