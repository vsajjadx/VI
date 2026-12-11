using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows.Forms;

#if VI_RUNNER
[assembly: System.Reflection.AssemblyTitle("VI")]
#endif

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
                string launchTiming = Environment.GetEnvironmentVariable("VI_LAUNCH_TIMING");
                if (!String.IsNullOrEmpty(launchTiming))
                    writer.WriteLine("VI_LAUNCH_TIMING " + launchTiming + " runner_utc=" + DateTime.UtcNow.ToString("O"));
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
                    var restart = new ViRestart();
                    Action<string, bool> line = (data, stdout) =>
                    {
                        if (data == null) return;
                        lock (writer)
                        {
                            writer.WriteLine(data);
                            if (data == "VI_TITLE_STARTED") titleStarted = true;
                            if (data == "VI_PRESTART_UI_ACKNOWLEDGED") acknowledged = true;
                            if (stdout) restart.ObserveStdout(data);
                        }
                    };
                    engine.OutputDataReceived += (sender, e) => line(e.Data, true);
                    engine.ErrorDataReceived += (sender, e) => line(e.Data, false);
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
                    bool managedPlay = Environment.GetEnvironmentVariable(ViRestart.Enabled) == "1"
                        && Environment.GetEnvironmentVariable("VI_PRESTART") == "1"
                        && !String.IsNullOrEmpty(Environment.GetEnvironmentVariable("VI_START_ACK"));
                    if (restart.Accepted(code, managedPlay, discovery, HasSetting("PREPARE_ONLY")))
                    {
                        try
                        {
                            ViRestart.StartLauncher(Application.ExecutablePath, args[0], log,
                                Environment.GetEnvironmentVariable("VI_START_ACK"),
                                Environment.GetEnvironmentVariable(ViRestart.LauncherHash));
                            writer.WriteLine("Vi restart: started the verified launcher for a new preparation and handoff.");
                            return 0;
                        }
                        catch (Exception error)
                        {
                            writer.WriteLine("Vi restart failed: " + error.Message);
                        }
                    }
                    if (code != 0 && ShouldReportExit(titleStarted, HasSetting("START_ACK"), acknowledged, discovery))
                        ViDialog.Show("VI exited with code " + code + ".\n\nLog file\n" + log, "VI",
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
