# Runs a command on a desktop of its own, so no window of the tests ever shows up in front of the user.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File tests/quiet.ps1 "node tests/smoke.mjs target/debug/moray.exe"
param([Parameter(Mandatory)][string]$Command)
Add-Type @'
using System; using System.ComponentModel; using System.Runtime.InteropServices;
public static class Quiet {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct Startup {
    public int cb; public string reserved, desktop, title; public int x, y, w, h, cw, ch, fill, flags; public short show, reserved2;
    public IntPtr reserved3, input, output, error; }
  [StructLayout(LayoutKind.Sequential)] struct Info { public IntPtr process, thread; public int pid, tid; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr mode, int flags, uint access, IntPtr security);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool CreateProcess(string app, string line, IntPtr a, IntPtr b, bool inherit, uint flags, IntPtr env, string dir, ref Startup s, out Info i);
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int which);
  [DllImport("kernel32.dll")] static extern bool SetHandleInformation(IntPtr h, int mask, int flags);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr h, out int code);
  public static int Run(string line, string dir) {
    // One for each run: on a shared one the tests take the focus from each other, and that closes open menus.
    var name = "moray-tests-" + System.Diagnostics.Process.GetCurrentProcess().Id;
    if (CreateDesktop(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero) == IntPtr.Zero) throw new Win32Exception();
    var s = new Startup { desktop = "winsta0\\" + name, flags = 0x100, input = GetStdHandle(-10), output = GetStdHandle(-11), error = GetStdHandle(-12) };
    s.cb = Marshal.SizeOf(s);
    foreach (var h in new[] { s.input, s.output, s.error }) SetHandleInformation(h, 1, 1);
    Info i; // 0x08000000: no console window either
    if (!CreateProcess(null, line, IntPtr.Zero, IntPtr.Zero, true, 0x08000000, IntPtr.Zero, dir, ref s, out i)) throw new Win32Exception();
    WaitForSingleObject(i.process, 0xFFFFFFFF);
    int code; GetExitCodeProcess(i.process, out code); return code;
  }
}
'@
exit [Quiet]::Run($Command, (Get-Location).Path)
