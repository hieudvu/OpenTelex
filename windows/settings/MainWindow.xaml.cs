using System.Reflection;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Graphics;

namespace OpenTelex.Settings;

public sealed partial class MainWindow : Window
{
    internal const string Caption = "Cài đặt OpenTelex";

    // the values behind the items of each list, in the order of MainWindow.xaml
    private static readonly string[] SwitchKeys = ["alt_z", "ctrl_shift", "off"];
    private static readonly string[] Methods = ["simple1", "telex", "simple2"];

    private readonly FileSystemWatcher _watcher;
    private readonly DispatcherQueueTimer _check;
    private bool _loading = true;

    public MainWindow()
    {
        InitializeComponent();
        Title = Caption;
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(AppTitleBar);
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "OpenTelex.ico"));
        SizeWindow();
        // "0.2.0-beta.1+<commit>": the version as released, without the commit
        var version = typeof(MainWindow).Assembly
            .GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion.Split('+')[0];
        Version.Text = $"Phiên bản {version}";

        Show(Config.Load());
        Startup.IsOn = Engine.OpenAtSignIn;
        _loading = false;
        Nav.SelectedItem = Nav.MenuItems[0];

        // Alt+Z in the typing app changes the file while this window is open
        Directory.CreateDirectory(Config.Folder);
        _watcher = new FileSystemWatcher(Config.Folder, "settings.ini")
        {
            NotifyFilter = NotifyFilters.FileName | NotifyFilters.LastWrite,
        };
        FileSystemEventHandler changed = (_, _) => DispatcherQueue.TryEnqueue(Reload);
        _watcher.Changed += changed;
        _watcher.Created += changed;
        _watcher.Renamed += (_, _) => DispatcherQueue.TryEnqueue(Reload);
        _watcher.EnableRaisingEvents = true;

        // the typing app may be started or quit at any time
        _check = DispatcherQueue.CreateTimer();
        _check.Interval = TimeSpan.FromSeconds(2);
        _check.Tick += (_, _) => CheckRunning();
        _check.Start();
        CheckRunning();

        Closed += (_, _) =>
        {
            _check.Stop();
            _watcher.Dispose();
        };
    }

    private void SizeWindow()
    {
        var window = Microsoft.UI.Win32Interop.GetWindowFromWindowId(AppWindow.Id);
        var scale = Engine.GetDpiForWindow(window) / 96.0;
        AppWindow.Resize(new SizeInt32((int)(960 * scale), (int)(720 * scale)));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.PreferredMinimumWidth = (int)(720 * scale);
            presenter.PreferredMinimumHeight = (int)(480 * scale);
        }
    }

    private void CheckRunning()
    {
        Stopped.IsOpen = !Engine.Running;
        StartButton.IsEnabled = Engine.Installed;
    }

    private void Reload()
    {
        _loading = true;
        Show(Config.Load());
        _loading = false;
    }

    private void Show(Config c)
    {
        Vietnamese.IsOn = c.Vietnamese;
        SwitchKey.SelectedIndex = Array.IndexOf(SwitchKeys, c.SwitchKey);
        Method.SelectedIndex = Array.IndexOf(Methods, c.Method);
        Tone.SelectedIndex = c.ModernTone ? 1 : 0;
        SpellCheck.IsOn = c.SpellCheck;
        RestoreInvalid.IsOn = c.RestoreInvalid;
        AllowZfwj.IsOn = c.AllowZfwj;
        UpperFirst.IsOn = c.UpperFirst;
        Correct.IsOn = c.Autocorrect;
        Regional.IsOn = c.Regional;
        KeepEnglish.IsOn = c.KeepEnglish;
        Learn.IsOn = c.Learn;
        Describe(c);
    }

    /// <summary>What depends on other settings.</summary>
    private void Describe(Config c)
    {
        RestoreInvalid.IsEnabled = c.SpellCheck;
        AllowZfwj.IsEnabled = c.SpellCheck;
        MethodDetail.Text = c.Method switch
        {
            "telex" => "Đầy đủ: w đứng riêng thành ư, [ và ] thành ơ và ư.",
            "simple2" => "Như Telex nhưng [ và ] giữ nguyên.",
            _ => "w chỉ thêm móc khi đứng sau a, o, u. Gõ “www”, “wifi” không bị đổi.",
        };
    }

    private static string Selected(ComboBox box, string[] values, string otherwise) =>
        box.SelectedIndex >= 0 && box.SelectedIndex < values.Length ? values[box.SelectedIndex] : otherwise;

    private void OnChanged(object sender, RoutedEventArgs e) => Save();

    private void OnSelected(object sender, SelectionChangedEventArgs e) => Save();

    private void Save()
    {
        if (_loading) return;
        var before = Config.Load();
        var after = before with
        {
            Vietnamese = Vietnamese.IsOn,
            SwitchKey = Selected(SwitchKey, SwitchKeys, before.SwitchKey),
            Method = Selected(Method, Methods, before.Method),
            ModernTone = Tone.SelectedIndex < 0 ? before.ModernTone : Tone.SelectedIndex == 1,
            SpellCheck = SpellCheck.IsOn,
            RestoreInvalid = RestoreInvalid.IsOn,
            AllowZfwj = AllowZfwj.IsOn,
            UpperFirst = UpperFirst.IsOn,
            Autocorrect = Correct.IsOn,
            Regional = Regional.IsOn,
            KeepEnglish = KeepEnglish.IsOn,
            Learn = Learn.IsOn,
        };
        Describe(after);
        if (after != before) Write(after);
    }

    private void Write(Config config)
    {
        var saved = config.Save();
        SaveFailed.IsOpen = !saved;
        if (saved) Engine.Reload();
    }

    private void OnStartupToggled(object sender, RoutedEventArgs e)
    {
        if (!_loading) Engine.OpenAtSignIn = Startup.IsOn;
    }

    private void OnStart(object sender, RoutedEventArgs e) => Engine.Start();

    private async void OnReset(object sender, RoutedEventArgs e)
    {
        if (!await Confirm("Đặt lại mọi cài đặt về mặc định?", "Những gì đã học về cách bạn gõ vẫn được giữ.", "Đặt lại")) return;
        Write(new Config());
        Reload();
    }

    private async void OnForget(object sender, RoutedEventArgs e)
    {
        if (await Confirm("Quên mọi thứ đã học?", "Không lấy lại được.", "Quên tất cả")) Engine.Forget();
    }

    private async Task<bool> Confirm(string title, string text, string action)
    {
        var dialog = new ContentDialog
        {
            XamlRoot = Root.XamlRoot,
            Title = title,
            Content = text,
            PrimaryButtonText = action,
            CloseButtonText = "Huỷ",
            DefaultButton = ContentDialogButton.Close,
        };
        return await dialog.ShowAsync() == ContentDialogResult.Primary;
    }

    private void OnPaneChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (args.SelectedItem is not NavigationViewItem item) return;
        PageTitle.Text = (string)item.Content;
        var tag = (string)item.Tag;
        General.Visibility = VisibleIf(tag == "general");
        Typing.Visibility = VisibleIf(tag == "typing");
        Autocorrect.Visibility = VisibleIf(tag == "autocorrect");
        About.Visibility = VisibleIf(tag == "about");
        Scroller.ChangeView(null, 0, null, true);
    }

    private static Visibility VisibleIf(bool on) => on ? Visibility.Visible : Visibility.Collapsed;
}
