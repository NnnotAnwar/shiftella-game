# Prints and checks the Windows resources build.rs embeds into the game executable:
# version info, icon and application manifest. Fails if any of them is missing.
#
#   pwsh scripts/check-win-resources.ps1 <shiftella-game.exe> [...]
param([Parameter(Mandatory = $true, ValueFromRemainingArguments = $true)][string[]]$Paths)

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class WinRes {
    [DllImport("kernel32", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern IntPtr LoadLibraryEx(string path, IntPtr file, uint flags);
    [DllImport("kernel32")] static extern bool FreeLibrary(IntPtr module);
    [DllImport("kernel32")] static extern IntPtr FindResource(IntPtr module, IntPtr name, IntPtr type);
    [DllImport("kernel32")] static extern uint SizeofResource(IntPtr module, IntPtr res);
    [DllImport("kernel32")] static extern IntPtr LoadResource(IntPtr module, IntPtr res);
    [DllImport("kernel32")] static extern IntPtr LockResource(IntPtr data);
    [DllImport("shell32", CharSet = CharSet.Unicode)]
    public static extern uint ExtractIconEx(string file, int index, IntPtr[] large, IntPtr[] small, uint count);
    const uint LOAD_LIBRARY_AS_DATAFILE = 0x2;
    const int RT_MANIFEST = 24;
    public static string Manifest(string path) {
        IntPtr m = LoadLibraryEx(path, IntPtr.Zero, LOAD_LIBRARY_AS_DATAFILE);
        if (m == IntPtr.Zero) return null;
        try {
            IntPtr r = FindResource(m, (IntPtr)1, (IntPtr)RT_MANIFEST);
            if (r == IntPtr.Zero) return null;
            uint size = SizeofResource(m, r);
            byte[] bytes = new byte[size];
            Marshal.Copy(LockResource(LoadResource(m, r)), bytes, 0, (int)size);
            return System.Text.Encoding.UTF8.GetString(bytes);
        } finally { FreeLibrary(m); }
    }
}
'@

$failed = $false
foreach ($p in $Paths) {
    $file = (Resolve-Path $p).Path
    Write-Host "=== $file"
    $v = (Get-Item $file).VersionInfo
    $v | Format-List ProductName, FileDescription, CompanyName, LegalCopyright, ProductVersion,
        FileVersion, OriginalFilename, InternalName | Out-String | Write-Host
    if ($v.ProductName -ne 'Shiftella' -or -not $v.FileVersion) {
        Write-Host "::error::$file has no version info"; $failed = $true
    }
    $icons = [WinRes]::ExtractIconEx($file, -1, $null, $null, 0)
    Write-Host "Icons: $icons"
    if ($icons -lt 1) { Write-Host "::error::$file has no icon"; $failed = $true }
    $manifest = [WinRes]::Manifest($file)
    if ($manifest) {
        Write-Host "Manifest:`n$manifest"
        foreach ($needle in 'asInvoker', 'PerMonitorV2', '8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a') {
            if ($manifest -notmatch [regex]::Escape($needle)) {
                Write-Host "::error::$file manifest lacks $needle"; $failed = $true
            }
        }
    } else {
        Write-Host "::error::$file has no application manifest"; $failed = $true
    }
}
if ($failed) { exit 1 }
