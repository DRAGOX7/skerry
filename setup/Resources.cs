// Copies the icon, the version and the manifest of one program into another. Used by build-rust.ps1.
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;

public static class Resources
{
    delegate bool Each(IntPtr module, IntPtr type, IntPtr name, IntPtr own);
    delegate bool EachLanguage(IntPtr module, IntPtr type, IntPtr name, ushort language, IntPtr own);
    [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr LoadLibraryExW(string file, IntPtr none, uint how);
    [DllImport("kernel32")] static extern bool FreeLibrary(IntPtr module);
    [DllImport("kernel32")] static extern bool EnumResourceNamesW(IntPtr module, IntPtr type, Each each, IntPtr own);
    [DllImport("kernel32")] static extern bool EnumResourceLanguagesW(IntPtr module, IntPtr type, IntPtr name, EachLanguage each, IntPtr own);
    [DllImport("kernel32")] static extern IntPtr FindResourceExW(IntPtr module, IntPtr type, IntPtr name, ushort language);
    [DllImport("kernel32")] static extern IntPtr LoadResource(IntPtr module, IntPtr found);
    [DllImport("kernel32")] static extern IntPtr LockResource(IntPtr loaded);
    [DllImport("kernel32")] static extern uint SizeofResource(IntPtr module, IntPtr found);
    [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr BeginUpdateResourceW(string file, bool clear);
    [DllImport("kernel32", SetLastError = true)] static extern bool UpdateResourceW(IntPtr update, IntPtr type, IntPtr name, ushort language, byte[] data, uint size);
    [DllImport("kernel32", SetLastError = true)] static extern bool EndUpdateResourceW(IntPtr update, bool discard);

    public static int Copy(string from, string to)
    {
        var all = new List<Tuple<int, IntPtr, ushort, byte[]>>();
        var m = LoadLibraryExW(from, IntPtr.Zero, 0x22); // only to read
        if (m == IntPtr.Zero) throw new Win32Exception();
        foreach (int type in new[] { 3, 14, 16, 24 }) // pictures, the icon that names them, version, manifest
            EnumResourceNamesW(m, (IntPtr)type, (a, t, name, o) => { EnumResourceLanguagesW(m, t, name, (a2, t2, n, language, o2) =>
            {
                var f = FindResourceExW(m, t2, n, language); var b = new byte[SizeofResource(m, f)];
                Marshal.Copy(LockResource(LoadResource(m, f)), b, 0, b.Length); all.Add(Tuple.Create(type, n, language, b)); return true;
            }, IntPtr.Zero); return true; }, IntPtr.Zero);
        FreeLibrary(m);
        var u = BeginUpdateResourceW(to, false);
        if (u == IntPtr.Zero) throw new Win32Exception();
        foreach (var r in all) if (!UpdateResourceW(u, (IntPtr)r.Item1, r.Item2, r.Item3, r.Item4, (uint)r.Item4.Length)) throw new Win32Exception();
        if (!EndUpdateResourceW(u, false)) throw new Win32Exception();
        return all.Count;
    }
}
