using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Windows.Forms;
using Microsoft.Win32;

[assembly: AssemblyTitle("GridMat Setup")]
[assembly: AssemblyDescription("Installer for GridMat Procedural Cutting-Mat & Swiss Calendar Wallpaper Engine")]
[assembly: AssemblyProduct("GridMat")]
[assembly: AssemblyVersion("0.1.0.0")]
[assembly: AssemblyFileVersion("0.1.0.0")]

namespace GridMatSetup
{
    static class Program
    {
        const string AppName = "GridMat";
        const string AppVersion = "0.1.0";
        const string Publisher = "GridMat Contributors";
        const string UninstallRegKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\GridMat";
        const string RunRegKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
        const string RunValueName = "GridMatDaemon";
        const string PayloadResourceName = "GridMatPayload.zip";

        [STAThread]
        static int Main(string[] args)
        {
            bool silent = false;
            bool createShortcuts = true;
            bool enableAutostart = false;
            bool writeRegistry = true;
            bool launchAfter = true;
            string installDir = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "Programs",
                "GridMat"
            );

            for (int i = 0; i < args.Length; i++)
            {
                string a = args[i];
                if (a.Equals("--silent", StringComparison.OrdinalIgnoreCase) ||
                    a.Equals("/S", StringComparison.OrdinalIgnoreCase))
                {
                    silent = true;
                    launchAfter = false;
                }
                else if (a.Equals("--install-dir", StringComparison.OrdinalIgnoreCase) && i + 1 < args.Length)
                {
                    installDir = args[++i];
                }
                else if (a.Equals("--no-shortcuts", StringComparison.OrdinalIgnoreCase))
                {
                    createShortcuts = false;
                }
                else if (a.Equals("--no-autostart", StringComparison.OrdinalIgnoreCase))
                {
                    enableAutostart = false;
                }
                else if (a.Equals("--autostart", StringComparison.OrdinalIgnoreCase))
                {
                    enableAutostart = true;
                }
                else if (a.Equals("--no-registry", StringComparison.OrdinalIgnoreCase))
                {
                    writeRegistry = false;
                }
                else if (a.Equals("--no-launch", StringComparison.OrdinalIgnoreCase))
                {
                    launchAfter = false;
                }
                else if (a.Equals("--launch", StringComparison.OrdinalIgnoreCase))
                {
                    launchAfter = true;
                }
            }

            if (silent)
            {
                try
                {
                    Install(installDir, createShortcuts, enableAutostart, writeRegistry, launchAfter);
                    return 0;
                }
                catch (Exception ex)
                {
                    Console.Error.WriteLine("GridMat Setup failed: " + ex.Message);
                    return 1;
                }
            }

            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            using (var form = new SetupForm(installDir))
            {
                Application.Run(form);
                return form.Succeeded ? 0 : 1;
            }
        }

        internal static void Install(
            string installDir,
            bool createShortcuts,
            bool enableAutostart,
            bool writeRegistry,
            bool launchAfter
        )
        {
            string fullDir = Path.GetFullPath(installDir);
            Directory.CreateDirectory(fullDir);

            // Gracefully terminate any running cuttingmat-desktop inside the target directory.
            foreach (var proc in Process.GetProcessesByName("cuttingmat-desktop"))
            {
                try
                {
                    string exePath = proc.MainModule != null ? proc.MainModule.FileName : "";
                    if (!string.IsNullOrEmpty(exePath) &&
                        exePath.StartsWith(fullDir, StringComparison.OrdinalIgnoreCase))
                    {
                        proc.Kill();
                        proc.WaitForExit(3000);
                    }
                }
                catch
                {
                    // Best-effort process stop; ignore access denied for other sessions.
                }
            }

            Assembly asm = Assembly.GetExecutingAssembly();
            using (Stream stream = asm.GetManifestResourceStream(PayloadResourceName))
            {
                if (stream == null)
                {
                    throw new InvalidOperationException("Embedded payload missing: " + PayloadResourceName);
                }
                using (var archive = new ZipArchive(stream, ZipArchiveMode.Read))
                {
                    foreach (var entry in archive.Entries)
                    {
                        if (string.IsNullOrEmpty(entry.Name))
                        {
                            continue;
                        }
                        string destPath = Path.GetFullPath(Path.Combine(fullDir, entry.FullName));
                        if (!destPath.StartsWith(fullDir, StringComparison.OrdinalIgnoreCase))
                        {
                            throw new InvalidOperationException("Refusing path-traversal archive entry: " + entry.FullName);
                        }
                        string parent = Path.GetDirectoryName(destPath);
                        if (!string.IsNullOrEmpty(parent))
                        {
                            Directory.CreateDirectory(parent);
                        }
                        entry.ExtractToFile(destPath, true);
                    }
                }
            }

            string desktopExe = Path.Combine(fullDir, "cuttingmat-desktop.exe");
            string uninstallExe = Path.Combine(fullDir, "GridMat-Uninstall.exe");
            string iconPath = Path.Combine(fullDir, "gridmat.ico");

            if (createShortcuts)
            {
                string startMenuDir = Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.StartMenu),
                    "Programs",
                    "GridMat"
                );
                Directory.CreateDirectory(startMenuDir);
                CreateShortcut(
                    Path.Combine(startMenuDir, "GridMat Settings.lnk"),
                    desktopExe,
                    "--settings",
                    fullDir,
                    iconPath,
                    "Open GridMat settings and calibration"
                );
                CreateShortcut(
                    Path.Combine(startMenuDir, "GridMat Sync Daemon.lnk"),
                    desktopExe,
                    "--daemon",
                    fullDir,
                    iconPath,
                    "Start the event-driven GridMat display-sync daemon"
                );
                CreateShortcut(
                    Path.Combine(startMenuDir, "Uninstall GridMat.lnk"),
                    uninstallExe,
                    "",
                    fullDir,
                    iconPath,
                    "Uninstall GridMat"
                );
            }

            if (writeRegistry)
            {
                using (RegistryKey key = Registry.CurrentUser.CreateSubKey(UninstallRegKey))
                {
                    if (key != null)
                    {
                        key.SetValue("DisplayName", AppName);
                        key.SetValue("DisplayVersion", AppVersion);
                        key.SetValue("Publisher", Publisher);
                        key.SetValue("DisplayIcon", File.Exists(iconPath) ? iconPath : desktopExe);
                        key.SetValue("InstallLocation", fullDir);
                        key.SetValue("UninstallString", "\"" + uninstallExe + "\"");
                        key.SetValue("NoModify", 1, RegistryValueKind.DWord);
                        key.SetValue("NoRepair", 1, RegistryValueKind.DWord);
                    }
                }
            }

            if (enableAutostart)
            {
                using (RegistryKey runKey = Registry.CurrentUser.CreateSubKey(RunRegKey))
                {
                    if (runKey != null)
                    {
                        runKey.SetValue(RunValueName, "\"" + desktopExe + "\" --daemon");
                    }
                }
            }

            if (launchAfter && File.Exists(desktopExe))
            {
                Process.Start(new ProcessStartInfo
                {
                    FileName = desktopExe,
                    Arguments = "--daemon",
                    WorkingDirectory = fullDir,
                    UseShellExecute = false,
                    CreateNoWindow = true
                });
                System.Threading.Thread.Sleep(350);
                Process.Start(new ProcessStartInfo
                {
                    FileName = desktopExe,
                    Arguments = "--settings",
                    WorkingDirectory = fullDir,
                    UseShellExecute = true
                });
            }
        }

        static void CreateShortcut(
            string linkPath,
            string targetPath,
            string arguments,
            string workDir,
            string iconPath,
            string description
        )
        {
            Type shellType = Type.GetTypeFromProgID("WScript.Shell");
            if (shellType == null)
            {
                return;
            }
            dynamic shell = Activator.CreateInstance(shellType);
            dynamic shortcut = shell.CreateShortcut(linkPath);
            shortcut.TargetPath = targetPath;
            shortcut.Arguments = arguments;
            shortcut.WorkingDirectory = workDir;
            shortcut.Description = description;
            if (File.Exists(iconPath))
            {
                shortcut.IconLocation = iconPath + ",0";
            }
            shortcut.Save();
        }
    }

    sealed class SetupForm : Form
    {
        public bool Succeeded { get; private set; }
        readonly TextBox _pathBox;
        readonly CheckBox _chkShortcuts;
        readonly CheckBox _chkAutostart;
        readonly CheckBox _chkLaunch;
        readonly Button _installBtn;
        readonly Label _statusLabel;

        public SetupForm(string defaultDir)
        {
            Text = "GridMat 0.1.0 Setup";
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;
            ClientSize = new Size(470, 290);
            BackColor = Color.FromArgb(20, 24, 29);
            ForeColor = Color.FromArgb(232, 239, 234);

            try
            {
                Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
            }
            catch { }

            var title = new Label
            {
                Text = "GridMat 0.1.0",
                Font = new Font("Segoe UI", 16, FontStyle.Bold),
                ForeColor = Color.FromArgb(232, 239, 234),
                Location = new Point(24, 20),
                AutoSize = true
            };
            var sub = new Label
            {
                Text = "Offline-first procedural cutting-mat & Swiss calendar wallpaper engine",
                Font = new Font("Segoe UI", 9),
                ForeColor = Color.FromArgb(165, 184, 176),
                Location = new Point(26, 52),
                AutoSize = true
            };
            var dirLbl = new Label
            {
                Text = "Install folder:",
                Location = new Point(26, 86),
                AutoSize = true
            };
            _pathBox = new TextBox
            {
                Text = defaultDir,
                Location = new Point(26, 108),
                Width = 338,
                BackColor = Color.FromArgb(30, 36, 44),
                ForeColor = Color.White,
                BorderStyle = BorderStyle.FixedSingle
            };
            var browseBtn = new Button
            {
                Text = "Browse...",
                Location = new Point(372, 106),
                Width = 74,
                Height = 25,
                FlatStyle = FlatStyle.Flat,
                BackColor = Color.FromArgb(38, 46, 56),
                ForeColor = Color.White
            };
            browseBtn.Click += (s, e) =>
            {
                using (var dlg = new FolderBrowserDialog { SelectedPath = _pathBox.Text })
                {
                    if (dlg.ShowDialog(this) == DialogResult.OK)
                    {
                        _pathBox.Text = dlg.SelectedPath;
                    }
                }
            };

            _chkShortcuts = new CheckBox
            {
                Text = "Create Start Menu shortcuts",
                Checked = true,
                Location = new Point(26, 144),
                AutoSize = true
            };
            _chkAutostart = new CheckBox
            {
                Text = "Start GridMat sync daemon when signing in to Windows",
                Checked = true,
                Location = new Point(26, 168),
                AutoSize = true
            };
            _chkLaunch = new CheckBox
            {
                Text = "Open GridMat Settings after installation",
                Checked = true,
                Location = new Point(26, 192),
                AutoSize = true
            };

            _statusLabel = new Label
            {
                Text = "Zero telemetry, zero network access.",
                ForeColor = Color.FromArgb(142, 162, 154),
                Location = new Point(26, 236),
                Size = new Size(290, 22)
            };

            _installBtn = new Button
            {
                Text = "Install",
                Location = new Point(342, 230),
                Size = new Size(104, 34),
                FlatStyle = FlatStyle.Flat,
                BackColor = Color.FromArgb(31, 90, 68),
                ForeColor = Color.White,
                Font = new Font("Segoe UI", 9.5f, FontStyle.Bold)
            };
            _installBtn.Click += OnInstallClick;

            Controls.AddRange(new Control[]
            {
                title, sub, dirLbl, _pathBox, browseBtn,
                _chkShortcuts, _chkAutostart, _chkLaunch,
                _statusLabel, _installBtn
            });
        }

        void OnInstallClick(object sender, EventArgs e)
        {
            _installBtn.Enabled = false;
            _statusLabel.Text = "Installing GridMat...";
            Application.DoEvents();
            try
            {
                Program.Install(
                    _pathBox.Text.Trim(),
                    _chkShortcuts.Checked,
                    _chkAutostart.Checked,
                    true,
                    _chkLaunch.Checked
                );
                Succeeded = true;
                _statusLabel.Text = "Installation complete.";
                MessageBox.Show(
                    this,
                    "GridMat 0.1.0 was installed successfully.",
                    "GridMat Setup",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Information
                );
                Close();
            }
            catch (Exception ex)
            {
                _installBtn.Enabled = true;
                _statusLabel.Text = "Install failed.";
                MessageBox.Show(
                    this,
                    "Installation failed:\n" + ex.Message,
                    "GridMat Setup",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Error
                );
            }
        }
    }
}
