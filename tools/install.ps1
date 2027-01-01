# furca installer for Windows:
#   irm https://raw.githubusercontent.com/lacodda/furca/main/tools/install.ps1 | iex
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

$name = "furca-$tag-x86_64-pc-windows-msvc"
$url = "$releases/download/$tag/$name.zip"
$dir = if ($env:FURCA_INSTALL_DIR) { $env:FURCA_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "Programs\furca" }
$tmp = Join-Path ([IO.Path]::GetTempPath()) "furca-install-$([guid]::NewGuid())"
New-Item -ItemType Directory -Force $tmp | Out-Null

$target = Join-Path $dir "furca.exe"
try {
    Write-Host "Downloading $url"
    # -UseBasicParsing: Windows PowerShell otherwise wants Internet Explorer's
    # engine, which Server Core and a fresh machine do not have.
    Invoke-WebRequest $url -OutFile (Join-Path $tmp "furca.zip") -UseBasicParsing
    # tar by its full path, not Expand-Archive: Windows PowerShell started from
    # PowerShell 7 inherits its module path, loads that Archive module, and
    # Expand-Archive then fails on an overload .NET Framework lacks. Windows has
    # carried bsdtar, which reads a zip, since 10 1803; a bare `tar` may be some
    # other one on PATH.
    & (Join-Path $env:SystemRoot "System32\tar.exe") -xf (Join-Path $tmp "furca.zip") -C $tmp
    if ($LASTEXITCODE -ne 0) { throw "tar could not unpack furca.zip" }
    New-Item -ItemType Directory -Force $dir | Out-Null
    # Started once before it takes the place of the one that is there: a program
    # that does not run on this machine changes nothing on it.
    $new = Join-Path $dir "furca.new.exe"
    Copy-Item (Join-Path $tmp "$name\furca.exe") $new -Force
    $starts = $false
    try {
        # Not with `&`: what Windows cannot load, PowerShell hands on to the
        # shell, which answers with a window and waits for a click.
        $start = New-Object Diagnostics.ProcessStartInfo $new, "--version"
        $start.UseShellExecute = $false
        $start.RedirectStandardOutput = $true
        $run = [Diagnostics.Process]::Start($start)
        $run.StandardOutput.ReadToEnd() | Out-Null
        $run.WaitForExit()
        $starts = $run.ExitCode -eq 0
    } catch {
        Write-Host $_.Exception.Message
    }
    if (-not $starts) {
        Remove-Item $new -Force -ErrorAction SilentlyContinue
        throw "furca $tag does not start on this system, so nothing was changed; build it here instead: cargo install --locked --git https://github.com/$repo furca"
    }
    # A running furca.exe cannot be overwritten, but it can be renamed: the
    # old one steps aside, so a furca that installs its own release - the
    # release engine's install step - replaces itself. It is deleted below,
    # or by the next install once it no longer runs.
    if (Test-Path $target) {
        Move-Item $target "$target.old-$([guid]::NewGuid())" -Force
    }
    Move-Item $new $target -Force
} finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
Get-ChildItem $dir -Filter "furca.exe.old-*" -ErrorAction SilentlyContinue |
    Remove-Item -Force -ErrorAction SilentlyContinue

# $env:FURCA_NO_PATH leaves the PATH alone: an install into a scratch
# directory, such as `furca release verify --install`, must not add it.
if ($env:FURCA_NO_PATH) {
    Write-Host "Installed furca $tag to $target"
    return
}

# The user PATH is edited in the registry, not through the .NET environment
# API: that call rewrites the value as REG_SZ, and a PATH stored as REG_SZ no
# longer expands entries such as
# %JAVA_HOME%\bin - they turn into literal text and silently stop working.
# Reading the raw value keeps those entries as typed; writing it back as
# ExpandString keeps the type. A PATH that cannot be edited is not a failed
# install: the binary is in place, the user is told where.
try {
    $key = Get-Item "HKCU:\Environment"
    $raw = [string]$key.GetValue("Path", "", "DoNotExpandEnvironmentNames")
    $entries = @($raw -split ";" | Where-Object { $_ })
    $wanted = $dir.TrimEnd("\")
    $present = $entries | Where-Object { $_.TrimEnd("\") -ieq $wanted }
    if (-not $present) {
        $value = if ($entries.Count -gt 0) { ($entries + $wanted) -join ";" } else { $wanted }
        Set-ItemProperty -Path "HKCU:\Environment" -Name Path -Value $value -Type ExpandString
        # Tell running shells and Explorer that the environment changed, the
        # way the System Properties dialog does; without it only new logins see
        # the entry.
        if (-not ("FurcaInstall.Env" -as [type])) {
            Add-Type -Namespace FurcaInstall -Name Env -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("user32.dll", SetLastError = true, CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
public static extern System.IntPtr SendMessageTimeout(System.IntPtr hWnd, uint Msg, System.UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out System.UIntPtr lpdwResult);
'@
        }
        $result = [System.UIntPtr]::Zero
        # HWND_BROADCAST = 0xffff, WM_SETTINGCHANGE = 0x1A, SMTO_ABORTIFHUNG = 0x2
        [FurcaInstall.Env]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [UIntPtr]::Zero, "Environment", 0x2, 5000, [ref]$result) | Out-Null
        Write-Host "Added $dir to your user PATH - open a new terminal to pick it up."
    }
} catch {
    Write-Host "Note: could not update the user PATH ($($_.Exception.Message)); add $dir to it yourself."
}
Write-Host "Installed furca $tag to $target"
