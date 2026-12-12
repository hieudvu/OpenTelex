using System.Text;

namespace OpenTelex.Settings;

/// <summary>
/// %APPDATA%\OpenTelex\settings.ini, shared with the typing app (../src/settings.rs):
/// one key=value per line, the same keys and defaults.
/// </summary>
internal sealed record Config
{
    public bool Vietnamese { get; init; } = true;
    public string Method { get; init; } = "simple1";
    public bool ModernTone { get; init; }
    public bool SpellCheck { get; init; } = true;
    public bool RestoreInvalid { get; init; } = true;
    public bool AllowZfwj { get; init; } = true;
    public bool UpperFirst { get; init; } = true;
    public bool Autocorrect { get; init; } = true;
    public bool Regional { get; init; } = true;
    public bool KeepEnglish { get; init; } = true;
    public bool Learn { get; init; } = true;
    public string SwitchKey { get; init; } = "alt_z";

    public static string Folder { get; } =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "OpenTelex");

    private static string FilePath => Path.Combine(Folder, "settings.ini");

    public static Config Load()
    {
        var config = new Config();
        string[] lines;
        try
        {
            lines = File.ReadAllLines(FilePath);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return config; // not written yet
        }
        foreach (var line in lines)
        {
            var at = line.IndexOf('=');
            if (at < 0) continue;
            var key = line[..at].Trim();
            var value = line[(at + 1)..].Trim();
            var on = value == "1";
            config = key switch
            {
                "vietnamese" => config with { Vietnamese = on },
                "method" => config with { Method = value is "telex" or "simple2" ? value : "simple1" },
                "modern_tone" => config with { ModernTone = on },
                "spell_check" => config with { SpellCheck = on },
                "restore_invalid" => config with { RestoreInvalid = on },
                "allow_zfwj" => config with { AllowZfwj = on },
                "upper_first" => config with { UpperFirst = on },
                "autocorrect" => config with { Autocorrect = on },
                "regional" => config with { Regional = on },
                "keep_english" => config with { KeepEnglish = on },
                "learn" => config with { Learn = on },
                "switch_key" => config with { SwitchKey = value is "ctrl_shift" or "off" ? value : "alt_z" },
                _ => config,
            };
        }
        return config;
    }

    /// <summary>Write the whole file at once: the typing app never reads half of it.</summary>
    public bool Save()
    {
        static char Flag(bool on) => on ? '1' : '0';
        var text = new StringBuilder()
            .Append($"method={Method}\nswitch_key={SwitchKey}\n")
            .Append($"vietnamese={Flag(Vietnamese)}\n")
            .Append($"modern_tone={Flag(ModernTone)}\n")
            .Append($"spell_check={Flag(SpellCheck)}\n")
            .Append($"restore_invalid={Flag(RestoreInvalid)}\n")
            .Append($"allow_zfwj={Flag(AllowZfwj)}\n")
            .Append($"upper_first={Flag(UpperFirst)}\n")
            .Append($"autocorrect={Flag(Autocorrect)}\n")
            .Append($"regional={Flag(Regional)}\n")
            .Append($"keep_english={Flag(KeepEnglish)}\n")
            .Append($"learn={Flag(Learn)}\n")
            .ToString();
        try
        {
            Directory.CreateDirectory(Folder);
            var temp = Path.Combine(Folder, "settings.ui.tmp");
            File.WriteAllText(temp, text);
            File.Move(temp, FilePath, overwrite: true);
            return true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return false;
        }
    }
}
