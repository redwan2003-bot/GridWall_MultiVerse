using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Windows.Forms;
using Microsoft.Win32;

[assembly: AssemblyTitle("GridMat Uninstaller")]
[assembly: AssemblyProduct("GridMat")]
[assembly: AssemblyVersion("0.1.0.0")]
[assembly: AssemblyFileVersion("0.1.0.0")]

namespace GridMatUninstall
{
    static class Program
    {
        const string UninstallRegKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\GridMat";
        const string RunRegKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
        const string RunValueName = "GridMatDaemon";

        [STAThread]
        static int Main(string[] args)
        {
            bool silent = false;
            foreach (string a in args)
            {
                if (a.Equals("--silent", StringComparison.OrdinalIgnoreCase) ||
                    a.Equals("/S", StringComparison.OrdinalIgnoreCase))
                {
                    silent = true;
                }
            }

            if (!silent)
            {
                var choice = MessageBox.Show(
                    "Remove GridMat 0.1.0 from this computer?",
                    "Uninstall GridMat",
                    MessageBoxButtons.YesNo,
                    MessageBoxIcon.Question
                );
                if (choice != DialogResult.Yes)
                {
                    return 0;
                }
            }

            try
            {
                string selfExe = Assembly.GetExecutingAssembly().Location;
                string installDir = Path.GetDirectoryName(selfExe);
                if (string.IsNullOrEmpty(installDir))
                {
                    return 1;
                }

                // Stop running daemon/settings processes inside installDir.
                foreach (var proc in Process.GetProcessesByName("cuttingmat-desktop"))
                {
                    try
                    {
                        string path = proc.MainModule != null ? proc.MainModule.FileName : "";
                        if (!string.IsNullOrEmpty(path) &&
                            path.StartsWith(installDir, StringComparison.OrdinalIgnoreCase))
                        {
                            proc.Kill();
                            proc.WaitForExit(3000);
                        }
                    }
                    catch { }
                }

                // Delete Start Menu shortcuts folder if it exists.
                string startMenuDir = Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.StartMenu),
                    "Programs",
                    "GridMat"
                );
                if (Directory.Exists(startMenuDir))
                {
                    try { Directory.Delete(startMenuDir, true); } catch { }
                }

                // Remove HKCU uninstall & autostart keys cleanly.
                try { Registry.CurrentUser.DeleteSubKeyTree(UninstallRegKey, false); } catch { }
                using (RegistryKey runKey = Registry.CurrentUser.OpenSubKey(RunRegKey, true))
                {
                    if (runKey != null)
                    {
                        try { runKey.DeleteValue(RunValueName, false); } catch { }
                    }
                }

                // Delete all installed sibling files except self.
                string[] files =
                {
                    "gridmat.exe",
                    "cuttingmat-desktop.exe",
                    "gridmat.ico",
                    "LICENSE-MIT",
                    "LICENSE-APACHE",
                    "README.md"
                };
                foreach (string name in files)
                {
                    string target = Path.Combine(installDir, name);
                    if (File.Exists(target))
                    {
                        try { File.Delete(target); } catch { }
                    }
                }

                // Schedule self-deletion after process exit via cmd ping delay.
                string selfName = Path.GetFileName(selfExe);
                var psi = new ProcessStartInfo
                {
                    FileName = "cmd.exe",
                    Arguments = "/C ping 127.0.0.1 -n 2 > nul & del /f /q \"" + selfExe + "\" & rmdir \"" + installDir + "\"",
                    CreateNoWindow = true,
                    UseShellExecute = false,
                    WindowStyle = ProcessWindowStyle.Hidden
                };
                try { Process.Start(psi); } catch { }
                if (!silent)
                {
                    MessageBox.Show(
                        "GridMat has been uninstalled (" + selfName + " cleanup queued).",
                        "Uninstall GridMat",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Information
                    );
                }
                return 0;
            }
            catch (Exception ex)
            {
                if (!silent)
                {
                    MessageBox.Show("Uninstall failed: " + ex.Message, "Uninstall GridMat", MessageBoxButtons.OK, MessageBoxIcon.Error);
                }
                return 1;
            }
        }
    }
}
