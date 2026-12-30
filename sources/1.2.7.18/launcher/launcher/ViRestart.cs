using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using System.Threading;

internal sealed class ViRestart
{
    internal const string Enabled = "VI_RESTART_THROUGH_LAUNCHER";
    internal const string LauncherHash = "VI_RESTART_LAUNCHER_SHA256";
    internal const string PriorRunner = "VI_RESTART_PREVIOUS_RUNNER";
    internal const string LaunchMutex = @"Local\VI.Runtime.Launch";

    private bool released, acknowledged, titleStarted, requested;

    internal void ObserveStdout(string line)
    {
        if (line == "VI_TITLE_STARTED") titleStarted = true;
        else if (line == "VI_PRESTART_RELEASE") released = true;
        else if (line == "VI_PRESTART_UI_ACKNOWLEDGED" && released) acknowledged = true;
        else if (line == "VI_RESTART_REQUESTED" && titleStarted && acknowledged) requested = true;
    }

    internal bool Accepted(int exitCode, bool managedPlay, bool discovery, bool prepareOnly)
    {
        return managedPlay && !discovery && !prepareOnly && requested && exitCode == 199;
    }

    private static bool SamePath(string first, string second)
    {
        return String.Equals(Path.GetFullPath(first), Path.GetFullPath(second), StringComparison.OrdinalIgnoreCase);
    }

    private static string LocalPath(string path)
    {
        string full = Path.GetFullPath(path);
        if (!Path.IsPathRooted(path) || full.StartsWith(@"\\", StringComparison.Ordinal))
            throw new IOException("VI restart requires the local installation.");
        for (string at = full; !String.IsNullOrEmpty(at); at = Path.GetDirectoryName(at))
            if ((File.Exists(at) || Directory.Exists(at)) && (File.GetAttributes(at) & FileAttributes.ReparsePoint) != 0)
                throw new IOException("VI restart cannot use redirected storage: " + at);
        return full;
    }

    internal static string VerifiedLauncherPath(string runner, string engine, string log, string ack)
    {
        string bin = Path.GetDirectoryName(LocalPath(runner));
        string root = Path.GetDirectoryName(bin);
        if (root == null || !SamePath(runner, Path.Combine(root, "bin", "VI-Runner.exe")) ||
            !SamePath(LocalPath(engine), Path.Combine(bin, "VI-Engine.exe")))
            throw new IOException("VI restart requires the Current VI engine and runner.");
        string fullLog = LocalPath(log);
        string fullAck = LocalPath(ack);
        if (!SamePath(Path.GetDirectoryName(fullLog), Path.Combine(root, "logs")) ||
            !Regex.IsMatch(Path.GetFileName(fullLog), @"\Avi-play-\d{8}-\d{9}\.log\z", RegexOptions.CultureInvariant) ||
            !fullAck.StartsWith(fullLog + ".", StringComparison.OrdinalIgnoreCase) ||
            !Regex.IsMatch(fullAck.Substring(fullLog.Length + 1), @"\A[0-9a-f]{32}\.ack\z", RegexOptions.CultureInvariant))
            throw new IOException("Invalid VI restart acknowledgement path.");
        return LocalPath(Path.Combine(root, "GTA-VI.exe"));
    }

    internal static bool MatchesLauncherHash(Stream launcher, string expected)
    {
        using (var sha = SHA256.Create())
            return String.Equals(BitConverter.ToString(sha.ComputeHash(launcher)).Replace("-", ""), expected,
                StringComparison.OrdinalIgnoreCase);
    }

    internal static void StartLauncher(string runner, string engine, string log, string ack, string launcherHash)
    {
        string launcher = VerifiedLauncherPath(runner, engine, log, ack);
        using (var executable = File.OpenRead(launcher))
        {
            if (!MatchesLauncherHash(executable, launcherHash))
                throw new IOException("VI restart launcher no longer matches the verified package.");
            File.Delete(ack);
            var start = new ProcessStartInfo(launcher)
            {
                WorkingDirectory = Path.GetDirectoryName(launcher),
                UseShellExecute = false
            };
            var env = start.EnvironmentVariables;
            foreach (string key in env.Keys.Cast<string>().Where(k => k.StartsWith("VI_", StringComparison.OrdinalIgnoreCase) ||
                k.StartsWith("LARP_", StringComparison.OrdinalIgnoreCase)).ToArray())
                env.Remove(key);
            using (var current = Process.GetCurrentProcess()) env[PriorRunner] = current.Id.ToString();
            using (var next = Process.Start(start))
                if (next == null) throw new IOException("The VI launcher could not restart.");
        }
    }

    internal static void WaitForPreviousRunner(string root)
    {
        string value = Environment.GetEnvironmentVariable(PriorRunner);
        if (value == null) return;
        Environment.SetEnvironmentVariable(PriorRunner, null);
        int pid;
        if (!Int32.TryParse(value, out pid) || pid <= 0) throw new IOException("Invalid VI restart runner.");
        try
        {
            using (var runner = Process.GetProcessById(pid))
            {
                if (!runner.HasExited && SamePath(runner.MainModule.FileName, Path.Combine(root, "bin", "VI-Runner.exe")) &&
                    !runner.WaitForExit(5000)) throw new IOException("The previous VI runner is still closing.");
            }
        }
        catch (ArgumentException) { } // The runner already exited.
        catch (InvalidOperationException) { } // The runner exited during the image lookup.

        using (var launch = new Mutex(false, LaunchMutex))
        {
            try
            {
                if (!launch.WaitOne(5000)) throw new IOException("The previous VI startup is still closing.");
            }
            catch (AbandonedMutexException) { } // The lock was acquired as the old launcher exited.
            launch.ReleaseMutex();
        }
    }
}
