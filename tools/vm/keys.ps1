# keys.ps1 -Exe <program> [-Open <file> | -ArgLine "<args>"] -Keys "<k1>;<k2>…" [-WaitSec n] [-Shot name.png] [-Leave] [-Soft]
# In the desktop session: start the program (with a file), bring it to the
# front, run each ';'-separated step 1.5 s apart, optionally capture the
# screen, then close it (unless -Leave). A step is SendKeys text, or
# "CLICK x,y" / "RCLICK x,y" / "DCLICK x,y" (screen pixels; "CLICK2 x1,y1,x2,y2": two quick clicks at two points), "MOVE x,y" (the
# pointer there in five steps, no button), "DRAG x1,y1,x2,y2"
# (a left-button drag in ten steps; "HOLD x1,y1,x2,y2" the same left held,
# then "UP"; "RDRAG x1,y1,x2,y2" / "MDRAG x1,y1,x2,y2" the right / middle button's drag, "RHOLD x1,y1,x2,y2" the
# right held, then "RUP"), "WHEEL x,y,n"
# (n notches, + up), "KEYDOWN ctrl" / "KEYUP ctrl" (shift, alt: a modifier
# held across steps; also space, enter, esc, insert, home, end, pgup, pgdn, the arrows and tab: a key held), "SIZE w,h" (the front window restored, w × h at 0,0),
# "CLOSE" (WM_CLOSE to the front window), "SHOT name.png" (a capture now),
# "WINS name.txt" (the program's top-level windows: handle, owner, visible,
# enabled, class, title — into shots/), "CURSOR name.txt" (the cursor now
# shown, by its IDC_ name when it is a system one — appended to shots/),
# "MODULES name.txt" (the program's loaded modules, one file name per line, into shots/), "FOCUS name.txt" (the keyboard focus of the front window's thread: the
# focus window's handle, class, visibility and its ancestors, and its
# untitled children — appended to shots/), "CLIP name.txt" (the clipboard's
# formats now, by number or registered name — appended to shots/), "TREE
# name.txt" (the front window's descendants, indented: class, title, visible,
# enabled, rectangle — into shots/), "FLOATAT x,y" (the first visible
# floating pane's mini-frame moved so that its top-left corner is at x,y,
# its size kept), "CLIPEMF name.emf" (the clipboard's enhanced metafile
# saved into shots/), "WINSX name.txt" (the program's top-level windows with owner, styles, taskbar flags and
# rectangle, appended to shots/), "WIN d" (Win+<letter>, e.g. Win+D; "WIN left|right|up|down": Win+an arrow), "TASKBAR name.txt" (the taskbar's buttons
# through UI Automation, appended to shots/), "TBCLICK text" (a click on the first taskbar button whose name has
# text), "SLEEP ms", "SCROLL name.txt" (the scroll bars of the front window
# and its descendants: range, page and position — appended to shots/), "HOLDLOG x,y,ms,H|V,name.txt[,range]" (the left
# button held at x,y for ms milliseconds on a window scroll bar of range 0..10000, or `range`: its position logged
# whenever it changes, as "t_ms pos", into shots/. Ours has no window scroll bars (it draws them itself): where the
# front window has none of that range the button is held all the same and the bar is read from the screen: the
# thumb: the rule is "no window scroll bar of that kind (H or V, any range) anywhere in the front window", then
# the bar is read from the 7 columns about x (V) or 7 rows about y (H), limited to the gray lines (R = G = B, 96
# to 242) around the held point, as the longest run of at least 10 dark (160 or less) lines, logged whenever it
# changes as "t_ms first last" (pixels along the bar, in screen coordinates), sampled every ~5 ms; the first line
# says "pixels", then "before ..." and "after ...". With a window bar of another range (the original) it reports
# "no bar with range N" and holds nothing. The button is always released.
# Logs next to itself.
param([Parameter(Mandatory)][string]$Exe, [string]$Open = '', [string]$ArgLine = '', [string]$Keys = '', [int]$WaitSec = 6, [string]$Shot = '', [switch]$Leave, [switch]$Soft, [string]$SoftLog = '')
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$log = Join-Path $here 'keys.log'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class In {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, int data, UIntPtr extra);
  [DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint flags);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int ht, bool repaint);
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsHungAppWindow(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  [StructLayout(LayoutKind.Sequential)] public struct CURSORINFO { public int cbSize; public int flags; public IntPtr hCursor; public int x; public int y; }
  [DllImport("user32.dll")] public static extern bool GetCursorInfo(ref CURSORINFO ci);
  [DllImport("user32.dll")] public static extern IntPtr LoadCursor(IntPtr inst, IntPtr id);
  [DllImport("user32.dll")] public static extern IntPtr GetCursor();
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] public static extern bool DrawIconEx(IntPtr hdc, int x, int y, IntPtr h, int w, int hh, int step, IntPtr brush, int flags);
  public static string Cursor() {
    var ci = new CURSORINFO(); ci.cbSize = Marshal.SizeOf(typeof(CURSORINFO));
    if (!GetCursorInfo(ref ci)) return "?";
    // With no mouse attached the system hides the cursor (no handle): the
    // front window's thread input still holds the one SetCursor chose.
    if (ci.hCursor == IntPtr.Zero) {
      uint pid; uint t = GetWindowThreadProcessId(GetForegroundWindow(), out pid);
      uint me = GetCurrentThreadId();
      if (AttachThreadInput(me, t, true)) { ci.hCursor = GetCursor(); AttachThreadInput(me, t, false); }
    }
    var names = new System.Collections.Generic.Dictionary<int, string> { {32512, "ARROW"}, {32513, "IBEAM"}, {32514, "WAIT"}, {32515, "CROSS"}, {32516, "UPARROW"}, {32642, "SIZENWSE"}, {32643, "SIZENESW"}, {32644, "SIZEWE"}, {32645, "SIZENS"}, {32646, "SIZEALL"}, {32648, "NO"}, {32649, "HAND"}, {32650, "APPSTARTING"}, {32651, "HELP"} };
    foreach (var kv in names) if (LoadCursor(IntPtr.Zero, (IntPtr)kv.Key) == ci.hCursor) return kv.Value + " at " + ci.x + "," + ci.y;
    return string.Format("{0:X} at {1},{2}", (long)ci.hCursor, ci.x, ci.y);
  }
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] public struct GTI { public int cb; public int flags; public IntPtr active, focus, capture, menu, move, caret; public RECT rc; }
  [DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(uint tid, ref GTI gti);
  [DllImport("user32.dll")] public static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr after, string cls, string title);
  [DllImport("user32.dll")] public static extern bool OpenClipboard(IntPtr h);
  [DllImport("user32.dll")] public static extern bool CloseClipboard();
  [DllImport("user32.dll")] public static extern uint EnumClipboardFormats(uint f);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClipboardFormatName(uint f, System.Text.StringBuilder s, int n);
  static string Desc(IntPtr h) {
    if (h == IntPtr.Zero) return "(none)";
    var c = new System.Text.StringBuilder(256); GetClassName(h, c, 256);
    var t = new System.Text.StringBuilder(256); GetWindowText(h, t, 256);
    return string.Format("{0:X} class={1} title={2} vis={3} en={4}", (long)h, c, t, IsWindowVisible(h), IsWindowEnabled(h));
  }
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int ht, uint flags);
  public static string FloatAt(uint pid, int x, int y) {
    string res = "no mini-frame";
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      var c = new System.Text.StringBuilder(256); GetClassName(h, c, 256);
      if (p == pid && c.ToString().StartsWith("Afx:MiniFrame") && IsWindowVisible(h)) {
        RECT r; GetWindowRect(h, out r);
        SetWindowPos(h, IntPtr.Zero, x, y, 0, 0, 0x0001 | 0x0004 | 0x0010);
        GetWindowRect(h, out r);
        res = string.Format("mini-frame now at {0},{1},{2},{3}", r.l, r.t, r.r, r.b);
        return false;
      }
      return true;
    }, IntPtr.Zero);
    return res;
  }
  public static string Focus() {
    var o = new System.Text.StringBuilder();
    IntPtr fg = GetForegroundWindow();
    uint pid; uint tid = GetWindowThreadProcessId(fg, out pid);
    var g = new GTI(); g.cb = Marshal.SizeOf(typeof(GTI));
    if (!GetGUIThreadInfo(tid, ref g)) return "no thread info\n";
    o.AppendFormat("foreground: {0}\nactive: {1}\nfocus: {2}\n", Desc(fg), Desc(g.active), Desc(g.focus));
    for (IntPtr p = GetParent(g.focus); p != IntPtr.Zero; p = GetParent(p)) o.AppendFormat("  parent: {0}\n", Desc(p));
    if (g.focus != IntPtr.Zero) {
      IntPtr c = IntPtr.Zero;
      while ((c = FindWindowEx(g.focus, c, null, "")) != IntPtr.Zero) o.AppendFormat("  untitled child: {0}\n", Desc(c));
    }
    return o.ToString();
  }
  static void Tree(IntPtr h, int depth, System.Text.StringBuilder o) {
    RECT r; GetWindowRect(h, out r);
    o.AppendFormat("{0}{1} [{2},{3},{4},{5}]\n", new string(' ', depth * 2), Desc(h), r.l, r.t, r.r, r.b);
    for (IntPtr c = GetWindow(h, 5); c != IntPtr.Zero; c = GetWindow(c, 2)) Tree(c, depth + 1, o);
  }
  public static string Tree() {
    var o = new System.Text.StringBuilder(); Tree(GetForegroundWindow(), 0, o); return o.ToString();
  }
  [StructLayout(LayoutKind.Sequential)] public struct SCROLLINFO { public uint cbSize, fMask; public int nMin, nMax; public uint nPage; public int nPos, nTrackPos; }
  [DllImport("user32.dll")] public static extern bool GetScrollInfo(IntPtr h, int bar, ref SCROLLINFO si);
  static void Scroll(IntPtr h, int depth, System.Text.StringBuilder o) {
    foreach (int bar in new[] { 0, 1 }) {
      var si = new SCROLLINFO(); si.cbSize = (uint)Marshal.SizeOf(typeof(SCROLLINFO)); si.fMask = 0x1F;
      if (GetScrollInfo(h, bar, ref si) && si.nMax > si.nMin) o.AppendFormat("{0}{1} {2}: min={3} max={4} page={5} pos={6}\n", new string(' ', depth * 2), Desc(h), bar == 0 ? "H" : "V", si.nMin, si.nMax, si.nPage, si.nPos);
    }
    for (IntPtr c = GetWindow(h, 5); c != IntPtr.Zero; c = GetWindow(c, 2)) Scroll(c, depth + 1, o);
  }
  public static string Scroll() {
    var o = new System.Text.StringBuilder(); Scroll(GetForegroundWindow(), 0, o); return o.ToString();
  }
  // The first window under h whose bar (0 = SB_HORZ, 1 = SB_VERT) has range max `max`, and a bar's position.
  public static IntPtr BarWindow(IntPtr h, int bar, int max) {
    var si = new SCROLLINFO(); si.cbSize = (uint)Marshal.SizeOf(typeof(SCROLLINFO)); si.fMask = 0x1F;
    if (GetScrollInfo(h, bar, ref si) && si.nMax == max) return h;
    for (IntPtr c = GetWindow(h, 5); c != IntPtr.Zero; c = GetWindow(c, 2)) { IntPtr r = BarWindow(c, bar, max); if (r != IntPtr.Zero) return r; }
    return IntPtr.Zero;
  }
  // Whether h or a window under it has a scroll bar of that kind (range > 0): the original's views do, ours draws its own.
  public static bool HasBar(IntPtr h, int bar) {
    var si = new SCROLLINFO(); si.cbSize = (uint)Marshal.SizeOf(typeof(SCROLLINFO)); si.fMask = 0x1F;
    if (GetScrollInfo(h, bar, ref si) && si.nMax > si.nMin) return true;
    for (IntPtr c = GetWindow(h, 5); c != IntPtr.Zero; c = GetWindow(c, 2)) if (HasBar(c, bar)) return true;
    return false;
  }
  public static int BarPos(IntPtr h, int bar) {
    var si = new SCROLLINFO(); si.cbSize = (uint)Marshal.SizeOf(typeof(SCROLLINFO)); si.fMask = 0x1F;
    return GetScrollInfo(h, bar, ref si) ? si.nPos : int.MinValue;
  }
  // The left button held at x,y for ms milliseconds, the bar's position logged whenever it changes: "t_ms pos" lines.
  public static string HoldLog(int x, int y, int ms, int bar, int max) {
    IntPtr w = BarWindow(GetForegroundWindow(), bar, max);
    if (w == IntPtr.Zero) return "no bar with range " + max + "\n";
    var o = new System.Text.StringBuilder(); SetCursorPos(x, y); System.Threading.Thread.Sleep(150);
    int last = BarPos(w, bar); o.AppendFormat("before {0}\n", last);
    var sw = System.Diagnostics.Stopwatch.StartNew();
    mouse_event(0x2, 0, 0, 0, UIntPtr.Zero);
    while (sw.ElapsedMilliseconds < ms) { int p = BarPos(w, bar); if (p != last) { o.AppendFormat("{0} {1}\n", sw.ElapsedMilliseconds, p); last = p; } }
    mouse_event(0x4, 0, 0, 0, UIntPtr.Zero);
    System.Threading.Thread.Sleep(300); o.AppendFormat("after {0}\n", BarPos(w, bar));
    return o.ToString();
  }
  [DllImport("user32.dll")] public static extern IntPtr GetClipboardData(uint f);
  [DllImport("gdi32.dll")] public static extern uint GetEnhMetaFileBits(IntPtr h, uint n, byte[] buf);
  public static byte[] ClipEmf() {
    if (!OpenClipboard(IntPtr.Zero)) return null;
    try {
      IntPtr h = GetClipboardData(14);
      if (h == IntPtr.Zero) return null;
      uint n = GetEnhMetaFileBits(h, 0, null);
      var b = new byte[n]; GetEnhMetaFileBits(h, n, b); return b;
    } finally { CloseClipboard(); }
  }
  public static string Clip() {
    if (!OpenClipboard(IntPtr.Zero)) return "clipboard busy\n";
    var o = new System.Text.StringBuilder();
    for (uint f = EnumClipboardFormats(0); f != 0; f = EnumClipboardFormats(f)) {
      var n = new System.Text.StringBuilder(256);
      int k = GetClipboardFormatName(f, n, 256);
      o.AppendFormat("{0} {1}\n", f, k > 0 ? n.ToString() : "");
    }
    CloseClipboard();
    return o.Length == 0 ? "(empty)\n" : o.ToString();
  }
  public static string List(uint pid) {
    var o = new System.Text.StringBuilder();
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid) {
        var c = new System.Text.StringBuilder(256); GetClassName(h, c, 256);
        var t = new System.Text.StringBuilder(256); GetWindowText(h, t, 256);
        o.AppendFormat("{0:X} owner={1:X} vis={2} en={3} class={4} title={5}\n", (long)h, (long)GetWindow(h, 4), IsWindowVisible(h), IsWindowEnabled(h), c, t);
      }
      return true;
    }, IntPtr.Zero);
    return o.ToString();
  }
}
'@
[In]::SetProcessDPIAware() | Out-Null
# Window styles (WINSX), Win-key chords (WIN), the taskbar's buttons through UI Automation (TASKBAR, TBCLICK): #156.
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Sp {
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int l, t, r, b; }
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  public static string List(uint pid) {
    var o = new System.Text.StringBuilder();
    o.AppendFormat("foreground={0:X}\n", (long)GetForegroundWindow());
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid) {
        var c = new System.Text.StringBuilder(256); GetClassName(h, c, 256);
        var t = new System.Text.StringBuilder(256); GetWindowText(h, t, 256);
        RECT r; GetWindowRect(h, out r);
        int s = GetWindowLong(h, -16), x = GetWindowLong(h, -20);
        o.AppendFormat("{0:X} owner={1:X} vis={2} iconic={3} style={4:X8} ex={5:X8} appwin={6} tool={7} topmost={8} rect={9},{10},{11},{12} class={13} title={14}\n", (long)h, (long)GetWindow(h, 4), IsWindowVisible(h), IsIconic(h), s, x, (x & 0x40000) != 0, (x & 0x80) != 0, (x & 0x8) != 0, r.l, r.t, r.r, r.b, c, t);
      }
      return true;
    }, IntPtr.Zero);
    return o.ToString();
  }
  public static void Win(byte vk) {
    keybd_event(0x5B, 0x5B, 1, UIntPtr.Zero); System.Threading.Thread.Sleep(40);
    keybd_event(vk, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(40);
    keybd_event(vk, 0, 2, UIntPtr.Zero); System.Threading.Thread.Sleep(40);
    keybd_event(0x5B, 0x5B, 3, UIntPtr.Zero);
  }
  public static void WinX(byte vk) {
    keybd_event(0x5B, 0x5B, 1, UIntPtr.Zero); System.Threading.Thread.Sleep(40);
    keybd_event(vk, 0, 1, UIntPtr.Zero); System.Threading.Thread.Sleep(40);
    keybd_event(vk, 0, 3, UIntPtr.Zero); System.Threading.Thread.Sleep(40);
    keybd_event(0x5B, 0x5B, 3, UIntPtr.Zero);
  }
}
'@
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
function Taskbar-Buttons {
    $root = [Windows.Automation.AutomationElement]::RootElement
    $cond = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ClassNameProperty, 'Shell_TrayWnd')
    $tray = $root.FindFirst([Windows.Automation.TreeScope]::Children, $cond)
    if (-not $tray) { return @() }
    $bc = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Button)
    @($tray.FindAll([Windows.Automation.TreeScope]::Descendants, $bc) | ForEach-Object { $r = $_.Current.BoundingRectangle; [pscustomobject]@{ Name = $_.Current.Name; Auto = $_.Current.AutomationId; X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2) } })
}
# Keep the display on while the steps run (ES_CONTINUOUS | ES_DISPLAY_REQUIRED):
# an idle VM turns it off and the captures freeze on its last frame.
[In]::SetThreadExecutionState([uint32]2147483650) | Out-Null
function Click([int]$x, [int]$y, [uint32]$down, [uint32]$up, [int]$times = 1, [int]$gap = 60) {
    [In]::SetCursorPos($x, $y) | Out-Null; Start-Sleep -Milliseconds 120
    # A gap other than 60 ms (DCLICK x,y,ms) also holds each press 40 ms, as a hand does.
    $hold = if ($gap -ne 60) { 40 } else { 0 }
    for ($i = 0; $i -lt $times; $i++) { [In]::mouse_event($down, 0, 0, 0, [UIntPtr]::Zero); if ($hold) { Start-Sleep -Milliseconds $hold }; [In]::mouse_event($up, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds $gap }
}
"start $(Get-Date -f s) $Exe $Open" | Out-File $log -Encoding utf8
# -Soft: our build in its software runner from the start (without it a launcher that
# falls back to it leaves the window to a child process, followed below).
if ($Soft) { $env:FV_SOFTWARE = '1' }
# -SoftLog name: the software runner's trace (FV_SOFTLOG) into shots\name.
if ($SoftLog) { $env:FV_SOFTLOG = Join-Path (Join-Path $here 'shots') $SoftLog }
$wsh = New-Object -ComObject WScript.Shell
$p = if ($ArgLine) { Start-Process -FilePath $Exe -ArgumentList $ArgLine -PassThru } elseif ($Open) { Start-Process -FilePath $Exe -ArgumentList "`"$Open`"" -PassThru } else { Start-Process -FilePath $Exe -PassThru }
# Fail fast, before any key: a program that died, or never showed a window, would send the keys to Windows (the
# maximise keys of hyperv.ps1 open Search, whose flyout then stays over every later shot). The wait is at least
# $WaitSec as before; a program that exits meanwhile ends the run at once (exit 3, "FAIL" in the log). A launcher that
# hands the window to a child process of the same name (ours: when its GPU start fails the launcher stays alive, its
# window hung, and runs the software runner as a child) is followed: from then on $p is the child, which holds the
# real window (AppActivate on the hung launcher would block, and MODULES would read the launcher's modules); $root, the
# process started here, is stopped with it.
$root = $p
$img = [IO.Path]::GetFileName($Exe)
function Stop-Started {
    if ($Leave) { return }
    foreach ($id in @($root.Id, $p.Id) | Select-Object -Unique) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
}
function Stop-Run([string]$Why) {
    "FAIL $Why" | Out-File $log -Append -Encoding utf8
    Stop-Started
    exit 3
}
# From then on $p is the child; true when it has just been taken (also called before every step below: a launcher
# whose GPU start fails slowly starts the child after the wait).
function Follow-Child {
    if ($script:p.Id -ne $root.Id) { return $false }
    $kid = @(Get-CimInstance Win32_Process -Filter "Name='$img' AND ParentProcessId=$($root.Id)" -ErrorAction SilentlyContinue) | Select-Object -First 1
    if (-not $kid) { return $false }
    $q = Get-Process -Id $kid.ProcessId -ErrorAction SilentlyContinue
    if (-not $q) { return $false }
    $script:p = $q
    "following the child process $($q.Id) of the launcher $($root.Id)" | Out-File $log -Append -Encoding utf8
    return $true
}
$t0 = Get-Date
while ($true) {
    $p.Refresh()
    Follow-Child | Out-Null
    if ($p.HasExited) {
        $code = $p.ExitCode
        $q = @(Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($Exe)) -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 }) | Select-Object -First 1
        if (-not $q) { Stop-Run "the program exited (code $code) before its window appeared: no key was sent" }
        $p = $q
    }
    $sec = ((Get-Date) - $t0).TotalSeconds
    # The launcher's window may be hung (a GPU start that fails slowly): the child is not there yet, so keep looking
    # for it after the wait while the window of the launcher is hung or still has none (IsHungAppWindow is true after
    # 5 s without an answer); a launcher that stays hung to the end of the time is a failure, not a window to drive.
    $hung = ($p.Id -eq $root.Id -and $p.MainWindowHandle -ne 0 -and [In]::IsHungAppWindow($p.MainWindowHandle))
    if ($sec -ge $WaitSec -and $p.MainWindowHandle -ne 0 -and -not $hung) { break }
    if ($hung -and $sec -ge $WaitSec + 24) { Stop-Run "the window of the program does not answer (and no child process took over) after $([int]$sec) s: no key was sent" }
    if ($sec -ge $WaitSec + 24) { Stop-Run "no window of the program after $([int]$sec) s: no key was sent" }
    Start-Sleep -Milliseconds 200
}
$ok = $wsh.AppActivate($p.Id)
"activated $ok pid $($p.Id)" | Out-File $log -Append -Encoding utf8
foreach ($k in ($Keys -split ';')) {
    # The child may appear while the steps run (the launcher's slow GPU failure): drive it from now on.
    if (Follow-Child) {
        for ($w = 0; $w -lt 50; $w++) { $p.Refresh(); if ($p.HasExited -or $p.MainWindowHandle -ne 0) { break }; Start-Sleep -Milliseconds 200 }
        $ok = $wsh.AppActivate($p.Id); "activated $ok pid $($p.Id)" | Out-File $log -Append -Encoding utf8
    }
    if (-not $k) { Start-Sleep -Milliseconds 1500; continue }
    if ($k -match '^(R|D)?CLICK (\d+),(\d+)(?:,(\d+))?$') {
        $x = [int]$Matches[2]; $y = [int]$Matches[3]
        switch ($Matches[1]) { 'R' { Click $x $y 0x8 0x10 1 $(if ($Matches[4]) { [int]$Matches[4] } else { 60 }) } 'D' { Click $x $y 0x2 0x4 2 $(if ($Matches[4]) { [int]$Matches[4] } else { 60 }) } default { Click $x $y 0x2 0x4 } }
    } elseif ($k -match '^CLICK2 (\d+),(\d+),(\d+),(\d+)$') {
        # Two quick left clicks at two points (within the double-click time, #423).
        Click ([int]$Matches[1]) ([int]$Matches[2]) 0x2 0x4
        [In]::SetCursorPos([int]$Matches[3], [int]$Matches[4]) | Out-Null; Start-Sleep -Milliseconds 40
        [In]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero); [In]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero)
    } elseif ($k -match '^MOVE (\d+),(\d+)$') {
        $x = [int]$Matches[1]; $y = [int]$Matches[2]
        for ($i = 4; $i -ge 0; $i--) { [In]::SetCursorPos($x - 2 * $i, $y) | Out-Null; Start-Sleep -Milliseconds 40 }
    } elseif ($k -match '^(DRAG|HOLD) (\d+),(\d+),(\d+),(\d+)$') {
        $x1 = [int]$Matches[2]; $y1 = [int]$Matches[3]; $x2 = [int]$Matches[4]; $y2 = [int]$Matches[5]
        [In]::SetCursorPos($x1, $y1) | Out-Null; Start-Sleep -Milliseconds 120
        [In]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 120
        for ($i = 1; $i -le 10; $i++) {
            [In]::SetCursorPos([int]($x1 + ($x2 - $x1) * $i / 10), [int]($y1 + ($y2 - $y1) * $i / 10)) | Out-Null; Start-Sleep -Milliseconds 60
        }
        Start-Sleep -Milliseconds 200
        if ($Matches[1] -eq 'DRAG') { [In]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero) }
    } elseif ($k -eq 'RUP') {
        [In]::mouse_event(0x10, 0, 0, 0, [UIntPtr]::Zero)
    } elseif ($k -match '^(RDRAG|MDRAG|RHOLD) (\d+),(\d+),(\d+),(\d+)$') {
        # A right (RDRAG) or middle (MDRAG) button drag in ten steps; RHOLD keeps the right button down (then RUP).
        $dn = if ($Matches[1] -ne 'MDRAG') { 0x8 } else { 0x20 }; $upb = if ($Matches[1] -ne 'MDRAG') { 0x10 } else { 0x40 }
        $x1 = [int]$Matches[2]; $y1 = [int]$Matches[3]; $x2 = [int]$Matches[4]; $y2 = [int]$Matches[5]
        [In]::SetCursorPos($x1, $y1) | Out-Null; Start-Sleep -Milliseconds 120
        [In]::mouse_event($dn, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 120
        for ($i = 1; $i -le 10; $i++) {
            [In]::SetCursorPos([int]($x1 + ($x2 - $x1) * $i / 10), [int]($y1 + ($y2 - $y1) * $i / 10)) | Out-Null; Start-Sleep -Milliseconds 60
        }
        Start-Sleep -Milliseconds 200
        if ($Matches[1] -ne 'RHOLD') { [In]::mouse_event($upb, 0, 0, 0, [UIntPtr]::Zero) }
    } elseif ($k -match '^KEY(DOWN|UP) (ctrl|shift|alt|space|enter|esc|insert|home|end|pgup|pgdn|up|down|left|right|tab)$') {
        # A modifier held across the next steps (KEYDOWN ctrl; WHEEL …; KEYUP ctrl);
        # a key too (KEYDOWN space; SHOT x.png; KEYUP space: a pushed button's look).
        $v = @{ ctrl = 0x11; shift = 0x10; alt = 0x12; space = 0x20; enter = 0x0D; esc = 0x1B; insert = 0x2D; home = 0x24; end = 0x23; pgup = 0x21; pgdn = 0x22; up = 0x26; down = 0x28; left = 0x25; right = 0x27; tab = 0x09 }[$Matches[2]]
        [In]::keybd_event([byte]$v, [byte][In]::MapVirtualKey($v, 0), $(if ($Matches[1] -eq 'UP') { 2 } else { 0 }), [UIntPtr]::Zero)
    } elseif ($k -match '^CHORD ((?:\w+\+)*)(\w+)$') {
        # Keys with their scan codes (a real keyboard's; SendKeys' Ctrl+letter
        # may come without one): CHORD ctrl+shift+P, CHORD F4, CHORD ctrl+0x4F.
        $mods = @($Matches[1].TrimEnd('+').Split('+') | Where-Object { $_ })
        $name = $Matches[2]
        $vkOf = @{ ctrl = 0x11; shift = 0x10; alt = 0x12 }
        $vk = if ($name -match '^0x[0-9a-fA-F]+$') { [Convert]::ToInt32($name, 16) } elseif ($name.Length -eq 1) { [int][char]$name.ToUpper() } elseif ($name -match '^F(\d+)$') { 0x6F + [int]$Matches[1] } else { 0 }
        foreach ($m in $mods) { $v = $vkOf[$m.ToLower()]; [In]::keybd_event([byte]$v, [byte][In]::MapVirtualKey($v, 0), 0, [UIntPtr]::Zero) }
        [In]::keybd_event([byte]$vk, [byte][In]::MapVirtualKey($vk, 0), 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 30
        [In]::keybd_event([byte]$vk, [byte][In]::MapVirtualKey($vk, 0), 2, [UIntPtr]::Zero)
        [array]::Reverse($mods)
        foreach ($m in $mods) { $v = $vkOf[$m.ToLower()]; [In]::keybd_event([byte]$v, [byte][In]::MapVirtualKey($v, 0), 2, [UIntPtr]::Zero) }
    } elseif ($k -match '^SIZE (\d+),(\d+)$') {
        # The front window restored and sized w × h at the screen's corner.
        $h = [In]::GetForegroundWindow()
        [In]::ShowWindow($h, 9) | Out-Null; Start-Sleep -Milliseconds 300
        [In]::MoveWindow($h, 0, 0, [int]$Matches[1], [int]$Matches[2], $true) | Out-Null
    } elseif ($k -eq 'CLOSE') {
        # WM_CLOSE to the front window (the program's own close path; .NET's
        # main-window lookup misses some windows).
        [In]::PostMessage([In]::GetForegroundWindow(), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    } elseif ($k -eq 'UP') {
        [In]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero)
    } elseif ($k -match '^WHEEL (\d+),(\d+),(-?\d+)$') {
        [In]::SetCursorPos([int]$Matches[1], [int]$Matches[2]) | Out-Null; Start-Sleep -Milliseconds 120
        $n = [int]$Matches[3]; $step = if ($n -gt 0) { 120 } else { -120 }
        for ($i = 0; $i -lt [Math]::Abs($n); $i++) { [In]::mouse_event(0x800, 0, 0, $step, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80 }
    } elseif ($k -match '^CURSOR (.+)$') {
        $c = [In]::Cursor()
        $c | Out-File (Join-Path (Join-Path $here 'shots') $Matches[1]) -Append -Encoding utf8
        # Not a system cursor: its image too (shots/cursor_<handle>.png).
        if ($c -match '^([0-9A-F]+) at ') {
            Add-Type -AssemblyName System.Drawing
            $bmp = New-Object System.Drawing.Bitmap 32, 32
            $g = [System.Drawing.Graphics]::FromImage($bmp); $g.Clear([System.Drawing.Color]::White)
            $dc = $g.GetHdc(); [In]::DrawIconEx($dc, 0, 0, [IntPtr][Convert]::ToInt64($Matches[1], 16), 32, 32, 0, [IntPtr]::Zero, 3) | Out-Null; $g.ReleaseHdc($dc)
            $g.Dispose(); $bmp.Save((Join-Path (Join-Path $here 'shots') ("cursor_" + $Matches[1] + ".png"))); $bmp.Dispose()
        }
    } elseif ($k -match '^FLOATAT (\d+),(\d+)$') {
        $r = [In]::FloatAt([uint32]$p.Id, [int]$Matches[1], [int]$Matches[2])
        "$k -> $r" | Out-File $log -Append -Encoding utf8
    } elseif ($k -match '^FOCUS (.+)$') {
        "--- after step $($k)`n" + [In]::Focus() | Out-File (Join-Path (Join-Path $here 'shots') $Matches[1]) -Append -Encoding utf8
    } elseif ($k -match '^CLIPEMF (.+)$') {
        $b = [In]::ClipEmf()
        if ($b) { [IO.File]::WriteAllBytes((Join-Path (Join-Path $here 'shots') $Matches[1]), $b) } else { "no EMF" | Out-File $log -Append -Encoding utf8 }
    } elseif ($k -match '^CLIP (.+)$') {
        "--- after step $($k)`n" + [In]::Clip() | Out-File (Join-Path (Join-Path $here 'shots') $Matches[1]) -Append -Encoding utf8
    } elseif ($k -match '^HOLDLOG (\d+),(\d+),(\d+),([HV]),([^,]+)(?:,(\d+))?$') {
        # The left button held at x,y for ms milliseconds on a window scroll bar of range 0..10000 (or the range
        # given last), H or V: the bar's position logged whenever it changes (t in ms from the press), into shots/.
        $range = if ($Matches[6]) { [int]$Matches[6] } else { 10000 }
        $bar = $(if ($Matches[4] -eq 'H') { 0 } else { 1 })
        $log_text = if ([In]::HasBar([In]::GetForegroundWindow(), $bar)) { [In]::HoldLog([int]$Matches[1], [int]$Matches[2], [int]$Matches[3], $bar, $range) } else {
            # No window scroll bar of that kind at all (ours draws its own): hold the button and read the thumb off the screen.
            if (-not ('Px' -as [type])) { Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class Px {
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, uint dx, uint dy, int data, UIntPtr extra);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int l, t, r, b; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  // The thumb: the longest run of >= 10 along-the-bar lines with a dark pixel (gray <= 160) in the 7-wide band.
  static string Thumb(Bitmap bmp, bool vert, int held) {
    var d = bmp.LockBits(new Rectangle(0, 0, bmp.Width, bmp.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb);
    int n = vert ? bmp.Height : bmp.Width, across = vert ? bmp.Width : bmp.Height;
    var bytes = new byte[d.Stride * bmp.Height]; Marshal.Copy(d.Scan0, bytes, 0, bytes.Length); bmp.UnlockBits(d);
    // The bar's own extent: the lines about the held point whose 7-wide band is all gray (R = G = B within 2, 96 to 242).
    Func<int, bool> barLine = i => {
      for (int j = 0; j < across; j++) {
        int o = vert ? i * d.Stride + j * 4 : j * d.Stride + i * 4;
        int b = bytes[o], g = bytes[o + 1], r = bytes[o + 2];
        if (Math.Abs(b - g) > 2 || Math.Abs(g - r) > 2 || r < 96 || r > 242) return false;
      }
      return true;
    };
    int lo = Math.Max(0, Math.Min(n - 1, held)), hi = lo;
    while (lo > 0 && barLine(lo - 1)) lo--;
    while (hi < n - 1 && barLine(hi + 1)) hi++;
    int best = 0, bestAt = -1, run = 0;
    for (int i = lo; i <= hi + 1; i++) {
      bool dark = false;
      for (int j = 0; i <= hi && j < across && !dark; j++) {
        int o = vert ? i * d.Stride + j * 4 : j * d.Stride + i * 4;
        dark = Math.Max(bytes[o], Math.Max(bytes[o + 1], bytes[o + 2])) <= 160;
      }
      if (dark) run++; else { if (run >= 10 && run > best) { best = run; bestAt = i - run; } run = 0; }
    }
    return bestAt < 0 ? "none" : (bestAt) + " " + (bestAt + best - 1);
  }
  public static string HoldLog(int x, int y, int ms, int bar) {
    bool vert = bar == 1; RECT wr; GetWindowRect(GetForegroundWindow(), out wr);
    int a0 = vert ? wr.t : wr.l, a1 = vert ? wr.b : wr.r;
    int w = vert ? 7 : a1 - a0, h = vert ? a1 - a0 : 7, cx = vert ? x - 3 : a0, cy = vert ? a0 : y - 3;
    var o = new System.Text.StringBuilder("pixels\n");
    SetCursorPos(x, y); System.Threading.Thread.Sleep(150);
    using (var bmp = new Bitmap(w, h, PixelFormat.Format32bppRgb)) using (var g = Graphics.FromImage(bmp)) {
      Func<string> look = () => { g.CopyFromScreen(cx, cy, 0, 0, new Size(w, h)); string t = Thumb(bmp, vert, (vert ? y : x) - a0); return t == "none" ? t : (a0 + int.Parse(t.Split(' ')[0])) + " " + (a0 + int.Parse(t.Split(' ')[1])); };
      string last = look(); o.AppendFormat("before {0}\n", last);
      var sw = System.Diagnostics.Stopwatch.StartNew();
      mouse_event(0x2, 0, 0, 0, UIntPtr.Zero);
      try {
        while (sw.ElapsedMilliseconds < ms) { string t = look(); if (t != last) { o.AppendFormat("{0} {1}\n", sw.ElapsedMilliseconds, t); last = t; } System.Threading.Thread.Sleep(5); }
      } finally { mouse_event(0x4, 0, 0, 0, UIntPtr.Zero); }
      System.Threading.Thread.Sleep(300); o.AppendFormat("after {0}\n", look());
    }
    return o.ToString();
  }
}
'@
            }
            [Px]::HoldLog([int]$Matches[1], [int]$Matches[2], [int]$Matches[3], $bar)
        }
        $log_text | Out-File (Join-Path (Join-Path $here 'shots') $Matches[5]) -Encoding utf8
    } elseif ($k -match '^SCROLL (.+)$') {
        "--- after step $($k)`n" + [In]::Scroll() | Out-File (Join-Path (Join-Path $here 'shots') $Matches[1]) -Append -Encoding utf8
    } elseif ($k -match '^TREE (.+)$') {
        [In]::Tree() | Out-File (Join-Path (Join-Path $here 'shots') $Matches[1]) -Encoding utf8
    } elseif ($k -match '^WINS (.+)$') {
        [In]::List([uint32]$p.Id) | Out-File (Join-Path (Join-Path $here 'shots') $Matches[1]) -Encoding utf8
    } elseif ($k -match '^MODULES (.+)$') {
        # The program's loaded modules (one file name per line; a 32-bit program under 64-bit PowerShell: a note).
        $m = try { @($p.Modules | ForEach-Object { $_.ModuleName }) -join "`n" } catch { "(modules not readable: $($_.Exception.Message))" }
        $m | Out-File (Join-Path (Join-Path $here 'shots') $Matches[1]) -Encoding utf8
    } elseif ($k -match '^WINSX (.+)$') {
        "--- $(Get-Date -f HH:mm:ss.fff)`n" + [Sp]::List([uint32]$p.Id) | Out-File (Join-Path (Join-Path $here 'shots') $Matches[1]) -Append -Encoding utf8
    } elseif ($k -match '^WIN (left|right|up|down)$') {
        [Sp]::WinX([byte](@{ left = 0x25; up = 0x26; right = 0x27; down = 0x28 }[$Matches[1]]))
    } elseif ($k -match '^WIN ([A-Za-z])$') {
        [Sp]::Win([byte][char]$Matches[1].ToUpper())
    } elseif ($k -match '^TASKBAR (.+)$') {
        $b = Taskbar-Buttons
        "--- $(Get-Date -f HH:mm:ss.fff) $($b.Count) buttons`n" + (($b | ForEach-Object { "$($_.Name) | $($_.Auto) | $($_.X),$($_.Y)" }) -join "`n") | Out-File (Join-Path (Join-Path $here 'shots') $Matches[1]) -Append -Encoding utf8
    } elseif ($k -match '^TBCLICK (.+)$') {
        $want = $Matches[1]
        $b = @(Taskbar-Buttons | Where-Object { $_.Name -like "*$want*" }) | Select-Object -First 1
        if ($b) { Click $b.X $b.Y 0x2 0x4 } else { "no taskbar button like $want" | Out-File $log -Append -Encoding utf8 }
    } elseif ($k -match '^SLEEP (\d+)$') {
        Start-Sleep -Milliseconds ([int]$Matches[1])
    } elseif ($k -match '^SHOT (.+)$') {
        & (Join-Path $here 'shot.ps1') -Out (Join-Path (Join-Path $here 'shots') $Matches[1])
    } else {
        $wsh.SendKeys($k)
    }
    "step $k" | Out-File $log -Append -Encoding utf8
    Start-Sleep -Milliseconds 1500
}
if ($Shot) { & (Join-Path $here 'shot.ps1') -Out (Join-Path (Join-Path $here 'shots') $Shot) }
Stop-Started
"done $(Get-Date -f s)" | Out-File $log -Append -Encoding utf8
