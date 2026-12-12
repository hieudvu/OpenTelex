using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using Microsoft.Win32;

namespace OpenTelex.Settings;

/// <summary>The typing app (OpenTelex.exe): talking to it, starting it, opening it at sign-in.</summary>
internal static partial class Engine
{
    // ../src/tray.rs
    private const uint ReloadSettings = 0x8002;
    private const uint ForgetLearned = 0x8003;

    private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";

    [LibraryImport("user32.dll", EntryPoint = "FindWindowW", StringMarshalling = StringMarshalling.Utf16)]
    private static partial nint FindWindow(string? className, string? title);

    [LibraryImport("user32.dll", EntryPoint = "PostMessageW")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool PostMessage(nint window, uint message, nint wparam, nint lparam);

    [LibraryImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static partial bool SetForegroundWindow(nint window);

    [LibraryImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static partial bool ShowWindow(nint window, int command);

    [LibraryImport("user32.dll")]
    public static partial uint GetDpiForWindow(nint window);

    public static nint FindByTitle(string title) => FindWindow(null, title);

    private static nint Tray => FindWindow("OpenTelexTray", null);

    public static bool Running => Tray != 0;

    public static void Reload()
    {
        if (Tray is var tray && tray != 0) PostMessage(tray, ReloadSettings, 0, 0);
    }

    public static void Forget()
    {
        if (Tray is var tray && tray != 0)
        {
            PostMessage(tray, ForgetLearned, 0, 0);
            return;
        }
        try
        {
            File.Delete(Path.Combine(Config.Folder, "learned.txt"));
        }
        catch (DirectoryNotFoundException)
        {
            // nothing was ever learned
        }
    }

    private static string ExePath =>
        Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "OpenTelex.exe"));

    public static bool Installed => File.Exists(ExePath);

    public static bool Start()
    {
        try
        {
            Process.Start(new ProcessStartInfo(ExePath, Background) { UseShellExecute = true });
            return true;
        }
        catch (Win32Exception)
        {
            return false;
        }
    }

    // started this way OpenTelex stays in the tray instead of opening this window (../src/main.rs)
    private const string Background = "--background";

    private static string SignInCommand => $"\"{ExePath}\" {Background}";

    public static bool OpenAtSignIn
    {
        get
        {
            using var key = Registry.CurrentUser.OpenSubKey(RunKey);
            return string.Equals(key?.GetValue("OpenTelex") as string, SignInCommand, StringComparison.OrdinalIgnoreCase);
        }
        set
        {
            using var key = Registry.CurrentUser.CreateSubKey(RunKey);
            if (value) key.SetValue("OpenTelex", SignInCommand);
            else key.DeleteValue("OpenTelex", throwOnMissingValue: false);
        }
    }
}
