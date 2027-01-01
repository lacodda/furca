# The furca window's installer for Windows:
#   irm https://raw.githubusercontent.com/lacodda/furca/main/tools/install-window.ps1 | iex
#
# Installs - or updates - the window for the current user: no administrator,
# nothing outside your own account. It runs the release's own setup silently,
# which puts Furca in the Start menu and in Apps. The command line is installed
# apart, by install.ps1.
$ErrorActionPreference = "Stop"

$repo = "lacodda/furca"

# Where the releases are: GitHub's page of them, unless $env:FURCA_RELEASES
# names another - a mirror, or the test that serves a release from the machine it
# runs on.
$releases = if ($env:FURCA_RELEASES) { $env:FURCA_RELEASES } else { "https://github.com/$repo/releases" }

# The tag comes from the /releases/latest redirect rather than the REST API:
# unauthenticated API calls are capped at 60 per hour per IP, and an installer
# that fails because someone else on the same address ran it is no installer.
# $env:FURCA_VERSION pins a specific release.
$tag = $env:FURCA_VERSION
if (-not $tag) {
    $request = [Net.HttpWebRequest]::Create("$releases/latest")
    $request.AllowAutoRedirect = $false
    $request.UserAgent = "furca-installer"
    try {
        $response = $request.GetResponse()
        $tag = ($response.Headers["Location"] -split "/")[-1]
        $response.Close()
    } catch {
        throw "Cannot resolve the latest release of ${repo}: $($_.Exception.Message)"
    }
}
if (-not $tag -or $tag -notmatch '^v\d') {
    throw "Cannot resolve the latest release of $repo - set `$env:FURCA_VERSION to a release tag (vX.Y.Z)"
}
$version = $tag.Substring(1)

$dir = Join-Path $env:LOCALAPPDATA "Furca"
$installed = Join-Path $dir "furca-desktop.exe"
$tmp = Join-Path ([IO.Path]::GetTempPath()) "furca-window-$([guid]::NewGuid())"
New-Item -ItemType Directory -Force $tmp | Out-Null

$aside = $null
try {
    $setup = Join-Path $tmp "Furca_${version}_x64-setup.exe"
    $url = "$releases/download/$tag/Furca_${version}_x64-setup.exe"
    Write-Host "Downloading $url"
    # The progress bar of Windows PowerShell slows the download itself down by an
    # order of magnitude.
    $progress = $ProgressPreference
    $ProgressPreference = "SilentlyContinue"
    try {
        Invoke-WebRequest $url -OutFile $setup -UseBasicParsing
    } finally {
        $ProgressPreference = $progress
    }

    # An open window may be halfway through a commit, and closing it is not an
    # installer's to do - the setup would: silently, it shuts down whatever holds
    # the file it replaces. A running program cannot be overwritten, but it can
    # be renamed: it steps aside and goes on running, and the next launch is the
    # new one.
    if ((Test-Path $installed) -and
        (Get-Process furca-desktop -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $installed })) {
        $aside = "$installed.old-$([guid]::NewGuid())"
        Move-Item $installed $aside
    }

    # Started as a process of its own and waited for: the arguments reach the
    # setup intact only this way.
    $run = Start-Process -FilePath $setup -ArgumentList "/S", "/CURRENTUSER" -PassThru -Wait
    if ($run.ExitCode -eq 2) {
        # An upgrade can stop at the old version's uninstaller, which the setup
        # runs first and gives up on when it does not answer 0. Its update mode
        # installs over the old files instead.
        $run = Start-Process -FilePath $setup -ArgumentList "/S", "/UPDATE", "/CURRENTUSER" -PassThru -Wait
    }
    if ($run.ExitCode -ne 0) {
        throw "The setup stopped with code $($run.ExitCode)"
    }
} catch {
    # Nothing new came: the program that stepped aside comes back.
    if ($aside -and -not (Test-Path $installed)) {
        Move-Item $aside $installed
    }
    throw
} finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

# The file, not the exit code, says what is installed: a setup can finish cleanly
# and leave the old version in place.
if (-not (Test-Path $installed)) {
    throw "The setup finished, but $installed is not there"
}
# Windows knows no early builds: 1.0.0-alpha.1 is 1.0.0 in a file's version.
$found = (Get-Item $installed).VersionInfo.FileVersion
if ($found -ne ($version -split "-")[0]) {
    throw "The setup finished, but $installed is version $found rather than $version"
}

# What stepped aside here or before, once nothing runs it any more.
Get-ChildItem $dir -Filter "furca-desktop.exe.old-*" -ErrorAction SilentlyContinue |
    Remove-Item -Force -ErrorAction SilentlyContinue

Write-Host "Installed the furca window $tag to $installed"
if ($aside) {
    Write-Host "The window that is open goes on as it was. Close it when you are done with it, and the next launch is $tag."
} else {
    Write-Host "Open it from the Start menu: Furca."
}
