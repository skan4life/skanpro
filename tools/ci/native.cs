// What the Windows smoke test (smoke-windows.ps1) needs from Windows itself:
// where a window is, who has the keyboard, and a mouse and a keyboard to
// use the browser with. Compiled by the script with Add-Type.
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class Native {
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] struct GUITHREADINFO {
        public int cbSize; public int flags;
        public IntPtr hwndActive, hwndFocus, hwndCapture, hwndMenuOwner, hwndMoveSize, hwndCaret;
        public RECT rcCaret;
    }
    [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort wVk, wScan; public uint dwFlags, time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Explicit)] struct INPUTUNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public INPUTUNION u; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern uint SendInput(uint count, INPUT[] inputs, int size);
    [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint type);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern short VkKeyScan(char c);
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref GUITHREADINFO info);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder name, int max);
    [DllImport("user32.dll")] static extern bool IsChild(IntPtr parent, IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int command);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr h, uint message, IntPtr w, IntPtr l, uint flags, uint wait, out IntPtr answer);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint process);
    [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr menu);
    [DllImport("user32.dll")] static extern uint GetMenuState(IntPtr menu, uint item, uint flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetMenuString(IntPtr menu, uint item, StringBuilder text, int max, uint flags);
    [DllImport("user32.dll")] static extern bool GetMenuItemRect(IntPtr h, IntPtr menu, uint item, out RECT r);
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern uint ExtractIconEx(string file, int index, IntPtr[] large, IntPtr[] small, uint count);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] static extern IntPtr GetWindowLongPtr(IntPtr h, int index);
    // The icon a window shows of itself: 0 the small one (lists of windows),
    // 1 the large one (the taskbar, the window switcher). Zero: none of its
    // own, or no answer within two seconds.
    public static IntPtr WindowIcon(IntPtr h, int which) {
        IntPtr icon;
        if (SendMessageTimeout(h, 0x7F, (IntPtr)which, IntPtr.Zero, 2, 2000, out icon) == IntPtr.Zero) return IntPtr.Zero;
        return icon;
    }
    // How many icons a program file carries.
    public static uint IconsIn(string file) { return ExtractIconEx(file, -1, null, null, 0); }
    // Left, top, width, height of the whole window, in screen pixels.
    public static int[] WindowRect(IntPtr h) {
        RECT r; GetWindowRect(h, out r);
        return new int[] { r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top };
    }
    // The same for the part the program draws.
    public static int[] ClientRect(IntPtr h) {
        RECT r; GetClientRect(h, out r);
        POINT p = new POINT(); ClientToScreen(h, ref p);
        return new int[] { p.X, p.Y, r.Right, r.Bottom };
    }
    // Who Windows gives the keys to: "the window itself" (our own top bar),
    // "a page (<window class>)" for a window inside ours, or the class of
    // whichever other window has them. Says so when another program is in
    // front or a menu is open.
    public static string Focus(IntPtr ours) {
        GUITHREADINFO g = new GUITHREADINFO(); g.cbSize = Marshal.SizeOf(typeof(GUITHREADINFO));
        if (!GetGUIThreadInfo(0, ref g)) return "nobody";
        StringBuilder name = new StringBuilder(256);
        if (g.hwndFocus == IntPtr.Zero) name.Append("no window"); else GetClassName(g.hwndFocus, name, 256);
        string who = g.hwndFocus == ours ? "the window itself"
            : IsChild(ours, g.hwndFocus) ? "a page (" + name + ")"
            : name.ToString();
        if (GetForegroundWindow() != ours) who += ", another program is in front";
        if ((g.flags & 0x1C) != 0) who += ", a menu is open (flags " + g.flags + ")";
        return who;
    }
    public static void MoveTo(int x, int y) {
        SetCursorPos(x, y);
        // And as input, which is what a window being dragged listens to.
        int w = GetSystemMetrics(0), hgt = GetSystemMetrics(1);
        mouse_event(0x8001, (uint)((x * 65536 + w / 2) / w), (uint)((y * 65536 + hgt / 2) / hgt), 0, UIntPtr.Zero);
    }
    public static void Down() { mouse_event(2, 0, 0, 0, UIntPtr.Zero); }
    public static void Up() { mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
    // The other button.
    public static void RightDown() { mouse_event(8, 0, 0, 0, UIntPtr.Zero); }
    public static void RightUp() { mouse_event(0x10, 0, 0, 0, UIntPtr.Zero); }
    // The one in the middle (the wheel, pressed).
    public static void MiddleDown() { mouse_event(0x20, 0, 0, 0, UIntPtr.Zero); }
    public static void MiddleUp() { mouse_event(0x40, 0, 0, 0, UIntPtr.Zero); }
    // The wheel turned by so many notches: down (towards the person) when
    // negative, as Windows counts them. One notch a moment, as a finger does.
    public static void Wheel(int notches) {
        int step = notches < 0 ? -120 : 120;
        for (int i = 0; i < Math.Abs(notches); i++) {
            mouse_event(0x0800, 0, 0, unchecked((uint)step), UIntPtr.Zero);
            System.Threading.Thread.Sleep(60);
        }
    }

    // What Windows has at a point of the screen: "over the page" for one of
    // the windows SKANPro floats over its pages (the dock's, its panels',
    // its menus': layered child windows, and Windows only counts their
    // pixels that show), "a page (<window class>)" for another window inside
    // ours, "the window itself", or the class of whatever else is there.
    public static string At(IntPtr ours, int x, int y) {
        POINT p = new POINT(); p.X = x; p.Y = y;
        IntPtr w = WindowFromPoint(p);
        if (w == IntPtr.Zero) return "nothing";
        if (w == ours) return "the window itself";
        StringBuilder name = new StringBuilder(256);
        GetClassName(w, name, 256);
        if (!IsChild(ours, w)) return name.ToString();
        // GWL_EXSTYLE; WS_EX_LAYERED.
        long style = GetWindowLongPtr(w, -20).ToInt64();
        return (style & 0x80000) != 0 ? "over the page" : "a page (" + name + ")";
    }
    // A window that stays on top of all the others (WS_EX_TOPMOST), as the
    // engine's mini player window does.
    public static bool OnTop(IntPtr w) {
        return (GetWindowLongPtr(w, -20).ToInt64() & 0x8) != 0;
    }

    // ----- a menu on the screen -----
    // Windows keeps a window of its own for every menu that pops up (its
    // class is "#32768") and tells whoever asks which menu that window
    // shows. So a menu the browser put up can be read from outside, line by
    // line, as Windows has it: not as the browser says it is.
    //
    // The window of the menu that a program (by its process number) has up,
    // and the menu in it; zero when it has none.
    static IntPtr MenuWindow(int process, out IntPtr menu) {
        menu = IntPtr.Zero;
        IntPtr w = IntPtr.Zero;
        while ((w = FindWindowEx(IntPtr.Zero, w, "#32768", null)) != IntPtr.Zero) {
            uint owner;
            GetWindowThreadProcessId(w, out owner);
            if (owner != (uint)process || !IsWindowVisible(w)) continue;
            IntPtr answer;
            // 0x01E1 asks the window for its menu (MN_GETHMENU).
            if (SendMessageTimeout(w, 0x01E1, IntPtr.Zero, IntPtr.Zero, 2, 2000, out answer) != IntPtr.Zero && answer != IntPtr.Zero) {
                menu = answer;
                return w;
            }
        }
        return IntPtr.Zero;
    }
    static string[] MenuParts(int process, bool keys) {
        IntPtr menu;
        if (MenuWindow(process, out menu) == IntPtr.Zero) return new string[0];
        int count = GetMenuItemCount(menu);
        List<string> parts = new List<string>();
        for (int i = 0; i < count; i++) {
            // By position (0x400). 0x800: a rule; 1 and 2: greyed, not to be picked.
            uint state = GetMenuState(menu, (uint)i, 0x400);
            if ((state & 0x800) != 0) { parts.Add("-"); continue; }
            StringBuilder text = new StringBuilder(512);
            GetMenuString(menu, (uint)i, text, 512, 0x400);
            string whole = text.ToString();
            // A tab parts the line's words from the name of its shortcut,
            // and "&&" stands for one "&".
            int tab = whole.IndexOf('\t');
            string words = (tab < 0 ? whole : whole.Substring(0, tab)).Replace("&&", "&");
            if (keys) parts.Add(tab < 0 ? "" : whole.Substring(tab + 1));
            else parts.Add((state & 3) != 0 ? "(" + words + ")" : words);
        }
        return parts.ToArray();
    }
    // The lines of that menu, joined by " | ": "-" for a rule, brackets
    // around a line that cannot be picked. Empty: the program has no menu up.
    public static string MenuOnScreen(int process) { return string.Join(" | ", MenuParts(process, false)); }
    // The shortcuts named at the right of the lines, in the same order.
    public static string MenuKeys(int process) { return string.Join(" | ", MenuParts(process, true)); }
    // Where a line of it is on the screen (left, top, width, height), the
    // lines counted from 0 with the rules among them. Empty: no such line.
    public static int[] MenuLine(int process, int index) {
        IntPtr menu; RECT r;
        if (MenuWindow(process, out menu) == IntPtr.Zero || index < 0 || index >= GetMenuItemCount(menu)) return new int[0];
        if (!GetMenuItemRect(IntPtr.Zero, menu, (uint)index, out r)) return new int[0];
        return new int[] { r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top };
    }
    // Where the whole menu is, the same way. Empty: no menu.
    public static int[] MenuRect(int process) {
        IntPtr menu; RECT r;
        IntPtr w = MenuWindow(process, out menu);
        if (w == IntPtr.Zero || !GetWindowRect(w, out r)) return new int[0];
        return new int[] { r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top };
    }
    // ----- the system's dialog for a folder or a file -----
    // The one Windows shows for IFileOpenDialog is a "#32770" window of the
    // program that asked; the name the person writes goes into an Edit in
    // its "File name" (or "Folder") field, the combo box with the id 1148.
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr dialog, int id);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SendMessageTimeoutW")] static extern IntPtr SendText(IntPtr h, uint message, IntPtr w, string l, uint flags, uint wait, out IntPtr answer);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SendMessageTimeoutW")] static extern IntPtr ReadText(IntPtr h, uint message, IntPtr w, StringBuilder l, uint flags, uint wait, out IntPtr answer);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder text, int max);
    delegate bool ChildProc(IntPtr h, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, ChildProc proc, IntPtr data);
    // The dialog a program (by its process number) has up; zero: none.
    public static IntPtr DialogOf(int process) {
        IntPtr w = IntPtr.Zero;
        while ((w = FindWindowEx(IntPtr.Zero, w, "#32770", null)) != IntPtr.Zero) {
            uint owner;
            GetWindowThreadProcessId(w, out owner);
            if (owner == (uint)process && IsWindowVisible(w)) return w;
        }
        return IntPtr.Zero;
    }
    // A window's title.
    public static string TitleOf(IntPtr h) {
        StringBuilder text = new StringBuilder(512);
        GetWindowText(h, text, 512);
        return text.ToString();
    }
    // The box a name is written in: the Edit inside the field with the id
    // 1148, or else the first Edit that shows.
    static IntPtr NameBox(IntPtr dialog) {
        IntPtr found = IntPtr.Zero, first = IntPtr.Zero;
        EnumChildWindows(dialog, delegate (IntPtr h, IntPtr data) {
            StringBuilder name = new StringBuilder(64);
            GetClassName(h, name, 64);
            if (name.ToString() != "Edit" || !IsWindowVisible(h)) return true;
            if (first == IntPtr.Zero) first = h;
            for (IntPtr up = GetParent(h); up != IntPtr.Zero && up != dialog; up = GetParent(up)) {
                if (GetDlgCtrlID(up) == 1148) { found = h; return false; }
            }
            return true;
        }, IntPtr.Zero);
        return found != IntPtr.Zero ? found : first;
    }
    // What that box holds.
    public static string NameIn(IntPtr dialog) {
        IntPtr box = NameBox(dialog), answer;
        if (box == IntPtr.Zero) return "(no box)";
        StringBuilder text = new StringBuilder(1024);
        // WM_GETTEXT.
        ReadText(box, 0x000D, (IntPtr)1024, text, 2, 2000, out answer);
        return text.ToString();
    }
    // Writes a path into that box and presses the dialog's OK ("Open",
    // "Select Folder") as its button does, by WM_COMMAND IDOK: no key or
    // click has to land, whoever has the keyboard. Says what it did.
    public static string Choose(IntPtr dialog, string path) {
        IntPtr box = NameBox(dialog), answer;
        if (box == IntPtr.Zero) return "no box to write in";
        // WM_SETTEXT.
        SendText(box, 0x000C, IntPtr.Zero, path, 2, 2000, out answer);
        string held = NameIn(dialog);
        SetForegroundWindow(dialog);
        PostMessage(dialog, 0x0111, (IntPtr)1, GetDlgItem(dialog, 1));
        return "wrote '" + held + "', pressed OK";
    }
    // Its Cancel, the same way.
    public static void Cancel(IntPtr dialog) { PostMessage(dialog, 0x0111, (IntPtr)2, GetDlgItem(dialog, 2)); }
    static void Key(byte key, bool up, int pause) {
        keybd_event(key, (byte)MapVirtualKey(key, 0), up ? 2u : 0u, UIntPtr.Zero);
        System.Threading.Thread.Sleep(pause);
    }
    // A key that stays down while something else is done (a click), and
    // comes up again afterwards.
    public static void Hold(byte key) { Key(key, false, 50); }
    public static void Release(byte key) { Key(key, true, 50); }
    // A key pressed the way fingers do it: the modifiers go down first and
    // come up last, and everything takes a moment.
    public static void Press(byte[] modifiers, byte key) {
        foreach (byte m in modifiers) Key(m, false, 50);
        Key(key, false, 50); Key(key, true, 50);
        for (int i = modifiers.Length - 1; i >= 0; i--) Key(modifiers[i], true, 50);
    }
    // Text typed key by key by a fast typist, with Shift where the keyboard
    // layout wants it.
    public static void Text(string text, int pause) {
        foreach (char c in text) {
            short v = VkKeyScan(c);
            byte key = (byte)(v & 0xFF); bool shift = (v & 0x100) != 0;
            if (shift) Key(0x10, false, pause);
            Key(key, false, pause); Key(key, true, pause);
            if (shift) Key(0x10, true, pause);
        }
    }
    static INPUT KeyInput(byte key, bool up) {
        INPUT i = new INPUT(); i.type = 1;
        i.u.ki.wVk = key; i.u.ki.wScan = (ushort)MapVirtualKey(key, 0); i.u.ki.dwFlags = up ? 2u : 0u;
        return i;
    }
    // The same keys handed to Windows in one go, with no time between them:
    // what macro keys, on-screen keyboards and password managers do.
    public static uint Burst(byte[] modifiers, string text) {
        List<INPUT> all = new List<INPUT>();
        foreach (byte m in modifiers) all.Add(KeyInput(m, false));
        foreach (char c in text) {
            short v = VkKeyScan(c);
            byte key = (byte)(v & 0xFF); bool shift = (v & 0x100) != 0;
            if (shift) all.Add(KeyInput(0x10, false));
            all.Add(KeyInput(key, false)); all.Add(KeyInput(key, true));
            if (shift) all.Add(KeyInput(0x10, true));
        }
        for (int i = modifiers.Length - 1; i >= 0; i--) all.Add(KeyInput(modifiers[i], true));
        return SendInput((uint)all.Count, all.ToArray(), Marshal.SizeOf(typeof(INPUT)));
    }

    // DPAPI, as the program seals the key of its saved passwords (D-110):
    // what Windows opens of a sealed blob for the person running this, with
    // the given extra words (or none), or null where it will not.
    [StructLayout(LayoutKind.Sequential)] struct DATA_BLOB { public int cbData; public IntPtr pbData; }
    [DllImport("crypt32.dll", SetLastError = true)] static extern bool CryptUnprotectData(ref DATA_BLOB input, IntPtr description, ref DATA_BLOB entropy, IntPtr reserved, IntPtr prompt, int flags, ref DATA_BLOB output);
    [DllImport("crypt32.dll", SetLastError = true, EntryPoint = "CryptUnprotectData")] static extern bool CryptUnprotectDataBare(ref DATA_BLOB input, IntPtr description, IntPtr entropy, IntPtr reserved, IntPtr prompt, int flags, ref DATA_BLOB output);
    [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr mem);
    [DllImport("crypt32.dll", SetLastError = true)] static extern bool CryptProtectData(ref DATA_BLOB input, IntPtr description, IntPtr entropy, IntPtr reserved, IntPtr prompt, int flags, ref DATA_BLOB output);
    // Sealed for this person by Windows (DPAPI), with no words of its own:
    // as Chromium seals the key to its passwords in `Local State`.
    public static byte[] Seal(byte[] plain) {
        GCHandle a = GCHandle.Alloc(plain, GCHandleType.Pinned);
        try {
            DATA_BLOB input = new DATA_BLOB(); input.cbData = plain.Length; input.pbData = a.AddrOfPinnedObject();
            DATA_BLOB output = new DATA_BLOB();
            if (!CryptProtectData(ref input, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, 1, ref output)) return null;
            byte[] sealedBytes = new byte[output.cbData];
            Marshal.Copy(output.pbData, sealedBytes, 0, output.cbData);
            LocalFree(output.pbData);
            return sealedBytes;
        } finally {
            a.Free();
        }
    }
    public static byte[] Unseal(byte[] sealedBytes, byte[] entropy) {
        GCHandle a = GCHandle.Alloc(sealedBytes, GCHandleType.Pinned);
        GCHandle b = entropy != null ? GCHandle.Alloc(entropy, GCHandleType.Pinned) : default(GCHandle);
        try {
            DATA_BLOB input = new DATA_BLOB(); input.cbData = sealedBytes.Length; input.pbData = a.AddrOfPinnedObject();
            DATA_BLOB output = new DATA_BLOB();
            bool ok;
            if (entropy != null) {
                DATA_BLOB extra = new DATA_BLOB(); extra.cbData = entropy.Length; extra.pbData = b.AddrOfPinnedObject();
                ok = CryptUnprotectData(ref input, IntPtr.Zero, ref extra, IntPtr.Zero, IntPtr.Zero, 1, ref output);
            } else {
                ok = CryptUnprotectDataBare(ref input, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, 1, ref output);
            }
            if (!ok) return null;
            byte[] opened = new byte[output.cbData];
            Marshal.Copy(output.pbData, opened, 0, output.cbData);
            LocalFree(output.pbData);
            return opened;
        } finally {
            a.Free();
            if (entropy != null) b.Free();
        }
    }

    [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);
    [DllImport("winmm.dll")] static extern uint timeEndPeriod(uint ms);
    // Two bursts of keys, the second `ms` after the first, on time however
    // busy the machine is; returns how far apart they went, in ms. A wait
    // in PowerShell is either coarse (Start-Sleep sleeps in 15.6 ms ticks)
    // or, spinning, left behind the busy processes for whole time slices
    // (514 ms for a 60 ms spin in run 48368381984): this sleeps in 1 ms
    // ticks, and wakes at the highest priority.
    public static long BurstThen(byte[] modifiers, string text, int ms, string then) {
        System.Threading.Thread thread = System.Threading.Thread.CurrentThread;
        System.Threading.ThreadPriority was = thread.Priority;
        timeBeginPeriod(1);
        thread.Priority = System.Threading.ThreadPriority.Highest;
        try {
            System.Diagnostics.Stopwatch clock = System.Diagnostics.Stopwatch.StartNew();
            Burst(modifiers, text);
            while (clock.ElapsedMilliseconds < ms - 2) System.Threading.Thread.Sleep(1);
            while (clock.ElapsedMilliseconds < ms) { }
            Burst(new byte[0], then);
            return clock.ElapsedMilliseconds;
        } finally {
            thread.Priority = was;
            timeEndPeriod(1);
        }
    }
}
