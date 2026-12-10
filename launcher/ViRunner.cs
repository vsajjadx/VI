using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows.Forms;

internal static class ViRunner
{
    private static string Quote(string value)
    {
        return "\"" + Regex.Replace(value, "(\\\\*)(\"|$)", m =>
            m.Groups[1].Value + m.Groups[1].Value + (m.Groups[2].Length == 0 ? "" : "\\\"")) + "\"";
    }

    internal static bool ShouldReportExit(bool titleStarted, bool waitsForHandoff, bool acknowledged, bool discovery)
    {
        return titleStarted && !discovery && (!waitsForHandoff || acknowledged);
    }

    private static bool HasSetting(string suffix)
    {
        return !String.IsNullOrEmpty(Environment.GetEnvironmentVariable("VI_" + suffix))
            || !String.IsNullOrEmpty(Environment.GetEnvironmentVariable("LARP_VI_" + suffix));
    }

    [STAThread]
    private static int Main(string[] args)
    {
        if (args.Length < 3) return 2;
        string log = args[1];
        try
        {
            using (var writer = new StreamWriter(log, false, new UTF8Encoding(false)))
            {
                writer.AutoFlush = true;
                writer.WriteLine("Vi executable: " + Path.GetFullPath(args[0]));
                writer.WriteLine("Vi executable version: " + FileVersionInfo.GetVersionInfo(args[0]).FileVersion);
                var info = new ProcessStartInfo(args[0])
                {
                    Arguments = String.Join(" ", args.Skip(2).Select(Quote)),
                    WorkingDirectory = Path.GetDirectoryName(args[0]),
                    UseShellExecute = false,
                    CreateNoWindow = true,
                    RedirectStandardOutput = true,
                    RedirectStandardError = true
                };
                using (var engine = new Process { StartInfo = info })
                {
                    bool titleStarted = false, acknowledged = false;
                    DataReceivedEventHandler line = (sender, e) =>
                    {
                        if (e.Data == null) return;
                        lock (writer)
                        {
                            writer.WriteLine(e.Data);
                            if (e.Data == "VI_TITLE_STARTED") titleStarted = true;
                            if (e.Data == "VI_PRESTART_UI_ACKNOWLEDGED") acknowledged = true;
                        }
                    };
                    engine.OutputDataReceived += line;
                    engine.ErrorDataReceived += line;
                    engine.Start();
                    engine.BeginOutputReadLine();
                    engine.BeginErrorReadLine();
                    engine.WaitForExit();
                    int code = engine.ExitCode;
                    uint raw = unchecked((uint)code);
                    writer.WriteLine("Vi exit: " + code + " (0x" + raw.ToString("X8") + ")" +
                        (raw == 0xC000001DU ? " STATUS_ILLEGAL_INSTRUCTION" : ""));
                    bool discovery = Environment.GetEnvironmentVariable("VI_DISCOVERY_ONLY") == "1"
                        || Environment.GetEnvironmentVariable("LARP_VI_DISCOVERY_ONLY") == "1";
                    if (code != 0 && ShouldReportExit(titleStarted, HasSetting("START_ACK"), acknowledged, discovery))
                        MessageBox.Show("Vi exited with code " + code + ".\n" + log, "Vi",
                            MessageBoxButtons.OK, MessageBoxIcon.Error);
                    return code;
                }
            }
        }
        catch (Exception ex)
        {
            try { File.AppendAllText(log, ex.ToString()); }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            return 1;
        }
    }
}
