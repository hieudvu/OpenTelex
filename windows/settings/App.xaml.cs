using Microsoft.UI.Xaml;

namespace OpenTelex.Settings;

public partial class App : Application
{
    private Mutex? _one;
    private Window? _window;

    public App()
    {
        // a XAML failure otherwise ends the process with only an error code
        UnhandledException += (_, e) => Log(e.Exception?.ToString() ?? e.Message);
        InitializeComponent();
    }

    private static void Log(string text)
    {
        try
        {
            Directory.CreateDirectory(Config.Folder);
            File.WriteAllText(Path.Combine(Config.Folder, "settings-crash.log"), $"{DateTime.Now:u}\n{text}\n");
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // nowhere to write it
        }
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        // one window: a second start brings the first to the front
        _one = new Mutex(true, @"Local\dev.hieuvd.opentelex.settings", out var first);
        if (!first)
        {
            var window = Engine.FindByTitle(MainWindow.Caption);
            if (window != 0)
            {
                Engine.ShowWindow(window, 9); // SW_RESTORE
                Engine.SetForegroundWindow(window);
            }
            Exit();
            return;
        }
        _window = new MainWindow();
        _window.Activate();
    }
}
