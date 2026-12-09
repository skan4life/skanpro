// Where a process keeps its memory, by kind: a walk over its address space
// (VirtualQueryEx), each committed page asked whether it is in the working
// set and whether it may be shared (QueryWorkingSetEx). Task Manager's
// "Memory" is the private working set: the pages in the working set that
// are not shared. For measure-youtube.ps1; compiled there with Add-Type
// (Windows PowerShell 5.1: C# 5, no newer syntax).
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Regions {
    [StructLayout(LayoutKind.Sequential)]
    struct MEMORY_BASIC_INFORMATION {
        public IntPtr BaseAddress;
        public IntPtr AllocationBase;
        public uint AllocationProtect;
        public ushort PartitionId;
        public UIntPtr RegionSize;
        public uint State;
        public uint Protect;
        public uint Type;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct WS_EX {
        public IntPtr VirtualAddress;
        public UIntPtr Attributes;
    }
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll")] static extern UIntPtr VirtualQueryEx(IntPtr h, IntPtr address, out MEMORY_BASIC_INFORMATION info, UIntPtr length);
    [DllImport("psapi.dll", SetLastError = true)] static extern bool QueryWorkingSetEx(IntPtr h, [In, Out] WS_EX[] pages, int size);

    const uint QUERY = 0x0400, READ = 0x0010;
    const uint MEM_COMMIT = 0x1000, MEM_PRIVATE = 0x20000, MEM_MAPPED = 0x40000, MEM_IMAGE = 0x1000000;
    const long PAGE = 4096;

    static void Add(Dictionary<string, long> into, string key, long value) {
        long had;
        into.TryGetValue(key, out had);
        into[key] = had + value;
    }
    static string Mb(long bytes) { return (bytes / 1048576.0).ToString("0.0", System.Globalization.CultureInfo.InvariantCulture); }

    // One line per kind of memory (private, mapped, image): committed,
    // in the working set, and in it without being shared, in MB; then the
    // regions of 1 MB or more that are not program files, the most private
    // first.
    public static string Of(int pid) {
        IntPtr h = OpenProcess(QUERY | READ, false, pid);
        if (h == IntPtr.Zero) return "could not open process " + pid + " (error " + Marshal.GetLastWin32Error() + ")";
        try {
            Dictionary<string, long> committed = new Dictionary<string, long>();
            Dictionary<string, long> resident = new Dictionary<string, long>();
            Dictionary<string, long> own = new Dictionary<string, long>();
            List<KeyValuePair<long, string>> big = new List<KeyValuePair<long, string>>();
            int infoSize = Marshal.SizeOf(typeof(MEMORY_BASIC_INFORMATION));
            int entrySize = Marshal.SizeOf(typeof(WS_EX));
            long address = 0;
            while (address < 0x7FFFFFFF0000L) {
                MEMORY_BASIC_INFORMATION info;
                if (VirtualQueryEx(h, new IntPtr(address), out info, new UIntPtr((uint)infoSize)) == UIntPtr.Zero) break;
                long size = (long)info.RegionSize.ToUInt64();
                if (size <= 0) break;
                if (info.State == MEM_COMMIT) {
                    string kind = info.Type == MEM_PRIVATE ? "private" : info.Type == MEM_MAPPED ? "mapped" : info.Type == MEM_IMAGE ? "image" : "other";
                    long pages = size / PAGE;
                    long valid = 0, alone = 0;
                    // (In pieces: a region may be large.)
                    for (long first = 0; first < pages; first += 65536) {
                        int count = (int)Math.Min(65536, pages - first);
                        WS_EX[] asked = new WS_EX[count];
                        for (int i = 0; i < count; i++) asked[i].VirtualAddress = new IntPtr(info.BaseAddress.ToInt64() + (first + i) * PAGE);
                        if (!QueryWorkingSetEx(h, asked, count * entrySize)) continue;
                        for (int i = 0; i < count; i++) {
                            ulong a = asked[i].Attributes.ToUInt64();
                            if ((a & 1UL) == 0) continue;
                            valid++;
                            if (((a >> 15) & 1UL) == 0) alone++;
                        }
                    }
                    Add(committed, kind, size);
                    Add(resident, kind, valid * PAGE);
                    Add(own, kind, alone * PAGE);
                    if (size >= 1048576 && kind != "image") {
                        big.Add(new KeyValuePair<long, string>(alone * PAGE, string.Format("{0} at {1:x}: {2} MB committed, {3} MB in the working set, {4} MB of it private (protection {5:x})",
                            kind, info.BaseAddress.ToInt64(), Mb(size), Mb(valid * PAGE), Mb(alone * PAGE), info.Protect)));
                    }
                }
                address = info.BaseAddress.ToInt64() + size;
            }
            StringBuilder said = new StringBuilder();
            foreach (string kind in new string[] { "private", "mapped", "image", "other" }) {
                long c;
                if (!committed.TryGetValue(kind, out c)) continue;
                long r, o;
                resident.TryGetValue(kind, out r);
                own.TryGetValue(kind, out o);
                said.AppendFormat("{0}: {1} MB committed, {2} MB in the working set, {3} MB of it private; ", kind, Mb(c), Mb(r), Mb(o));
            }
            big.Sort(delegate(KeyValuePair<long, string> x, KeyValuePair<long, string> y) { return y.Key.CompareTo(x.Key); });
            for (int i = 0; i < Math.Min(12, big.Count); i++) said.Append("\n      " + big[i].Value);
            return said.ToString();
        } finally {
            CloseHandle(h);
        }
    }
}
