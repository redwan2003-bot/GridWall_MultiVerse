param(
    [string]$Version = "0.1.1",
    [string]$ReleaseDir = "target\release",
    [string]$OutputDir = "releases\windows"
)
$ErrorActionPreference = "Stop"

$csc = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if (-not (Test-Path $csc)) {
    throw "csc.exe not found at $csc"
}

$icon = "packaging\windows\gridmat.ico"
if (-not (Test-Path $icon)) {
    python scripts\generate_app_icons.py
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$stage = Join-Path $env:TEMP ("gridmat-setup-stage-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $stage | Out-Null

try {
    $uninstallExe = Join-Path $stage "GridMat-Uninstall.exe"
    & $csc /nologo /target:winexe /optimize+ "/win32icon:$icon" "/out:$uninstallExe" `
        /r:System.dll /r:System.Windows.Forms.dll `
        packaging\windows\GridMatUninstall.cs
    if ($LASTEXITCODE -ne 0) { throw "Failed compiling GridMat-Uninstall.exe" }

    Copy-Item (Join-Path $ReleaseDir "gridmat.exe") $stage -Force
    Copy-Item (Join-Path $ReleaseDir "cuttingmat-desktop.exe") $stage -Force
    Copy-Item $icon (Join-Path $stage "gridmat.ico") -Force
    Copy-Item "LICENSE-MIT" $stage -Force
    Copy-Item "LICENSE-APACHE" $stage -Force
    Copy-Item "README.md" $stage -Force

    $payloadZip = Join-Path $stage "GridMatPayload.zip"
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $stagePayload = Join-Path $stage "payload"
    New-Item -ItemType Directory -Force -Path $stagePayload | Out-Null
    foreach ($f in @("gridmat.exe", "cuttingmat-desktop.exe", "GridMat-Uninstall.exe", "gridmat.ico", "LICENSE-MIT", "LICENSE-APACHE", "README.md")) {
        Copy-Item (Join-Path $stage $f) $stagePayload -Force
    }
    [System.IO.Compression.ZipFile]::CreateFromDirectory($stagePayload, $payloadZip, [System.IO.Compression.CompressionLevel]::Optimal, $false)

    $setupExe = Join-Path $OutputDir "GridMat-Setup-$Version-x86_64.exe"
    & $csc /nologo /target:winexe /optimize+ "/win32icon:$icon" "/out:$setupExe" `
        "/resource:$payloadZip,GridMatPayload.zip" `
        /r:System.dll /r:System.Drawing.dll /r:System.Windows.Forms.dll `
        /r:System.IO.Compression.dll /r:System.IO.Compression.FileSystem.dll /r:Microsoft.CSharp.dll `
        packaging\windows\GridMatSetup.cs
    if ($LASTEXITCODE -ne 0) { throw "Failed compiling GridMat-Setup-$Version-x86_64.exe" }

    $len = (Get-Item $setupExe).Length
    Write-Host ("BUILT {0} ({1:N2} MiB)" -f $setupExe, ($len / 1MB))
}
finally {
    if (Test-Path $stage) {
        Remove-Item -Path $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
