# Runs real updates against a local server with a throwaway key: good, forged
# and broken ones. Keeps to a temporary folder. Takes about a minute.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
if (Get-Process go-viet -ErrorAction SilentlyContinue) { throw 'Exit Gõ Việt first.' }
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class W {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, int[] r);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, StringBuilder l);
    public static string Text(IntPtr h, int id) { var b = new StringBuilder(1024); SendMessageW(GetDlgItem(h, id), 0xD, (IntPtr)1024, b); return b.ToString(); }
    public static uint Pid(IntPtr h) { uint p; GetWindowThreadProcessId(h, out p); return p; }
}
'@
$root = Split-Path $PSScriptRoot
$work = Join-Path $env:TEMP "go-viet-update-test-$PID"
$app = "$work\Bộ gõ thử"; $site = "$work\site"; $build = "$root\target\update-test"
$program = "$app\go-viet.exe"; $port = 48731
$STATUS = 150; $UPDATE = 160; $VERSION = 161
$failures = 0

function Find($class) { [W]::FindWindowW($class, [NullString]::Value) }
function Wait-Until($seconds, [scriptblock]$test) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) { $r = & $test; if ($r) { return $r }; Start-Sleep -Milliseconds 100 }
    $null
}
function Check($name, $ok, $detail) {
    if ($ok) { "ok    $name" } else { $script:failures++; "FAIL  $name  $detail" }
}
function Cargo($arguments) {
    cmd /c "cargo $arguments --quiet --locked --manifest-path `"$root\Cargo.toml`" --target-dir `"$build`" 2>&1"
    if ($LASTEXITCODE -ne 0) { throw "cargo $arguments failed" }
}
function Sign($file, $key) {
    $env:GO_VIET_SIGNING_KEY = [IO.File]::ReadAllText("$work\$key.sec")
    & "$build\debug\examples\sign_update.exe" sign $file "$work\$key.pub"
    if ($LASTEXITCODE -ne 0) { throw 'signing failed' }
}
function Publish($version, $file, $key = 'real') {
    New-Item -ItemType Directory -Force "$site\latest\download", "$site\download\v$version" | Out-Null
    Copy-Item $file "$site\download\v$version\go-viet.exe" -Force
    $hash = (Get-FileHash $file -Algorithm SHA256).Hash
    [IO.File]::WriteAllText("$site\latest\download\update.json",
        "{`"version`":`"$version`",`"sha256`":`"$hash`",`"notes`":`"Bản thử`"}")
    Sign "$site\latest\download\update.json" $key
}
# Presses the button, answers the question with Yes, returns what is then shown.
function Update-App {
    $window = Find 'GoViet.Settings'
    [void][W]::PostMessageW($window, 0x111, [IntPtr]$UPDATE, [W]::GetDlgItem($window, $UPDATE))
    Start-Sleep -Milliseconds 300
    Wait-Until 40 {
        if (-not (Get-Process go-viet -ErrorAction SilentlyContinue)) { throw 'Gõ Việt was closed during the test.' }
        $box = [W]::FindWindowW('#32770', 'Gõ Việt')
        if ($box -ne 0 -and [W]::Pid($box) -in (Get-Process go-viet).Id) {
            [void][W]::PostMessageW($box, 0x111, 6, 0); Start-Sleep -Milliseconds 300; return
        }
        $now = Find 'GoViet.Settings'
        if ($now -ne 0 -and [W]::IsWindowEnabled([W]::GetDlgItem($now, $UPDATE))) { [W]::Text($now, $STATUS) }
    }
}
function Refused($name, $expected) {
    $watch = [Diagnostics.Stopwatch]::StartNew(); $before = (Get-FileHash $program).Hash; $tray = [W]::Pid((Find 'GoViet.Tray'))
    $text = Update-App
    Check "$name ($([int]$watch.Elapsed.TotalSeconds) s)" ($text -match $expected) "said: $text"
    $left = @(Get-ChildItem $app -File | Where-Object Name -ne 'go-viet.exe').Name
    Check '      old program untouched' ((Get-FileHash $program).Hash -eq $before -and -not $left) "left: $left"
    if ($name -notmatch 'start') { Check '      tray kept running' ([W]::Pid((Find 'GoViet.Tray')) -eq $tray) }
}

New-Item -ItemType Directory $work, $app, $site | Out-Null
$server = $null
try {
    $env:GO_VIET_TEST_URL = "http://localhost:$port"
    $env:GO_VIET_TEST_VERSION = '0.1.0'; $env:GO_VIET_TEST_KEY = ''
    Cargo 'build -p go-viet --example sign_update --features update-test'
    foreach ($name in 'real', 'other') { & "$build\debug\examples\sign_update.exe" keygen "$work\$name.sec" "$work\$name.pub" }
    $env:GO_VIET_TEST_KEY = (Get-Content "$work\real.pub")[1]
    Cargo 'build -p go-viet --bins --features update-test'
    Copy-Item "$build\debug\go-viet.exe" $program
    $env:GO_VIET_TEST_VERSION = '0.2.0'
    Cargo 'build -p go-viet --bins --features update-test'
    $new = "$work\new.exe"; Copy-Item "$build\debug\go-viet.exe" $new
    # Passes the self check, then does nothing: the update must be undone.
    $dead = "$work\dead.exe"
    Add-Type -OutputType WindowsApplication -OutputAssembly $dead 'class P { static int Main() { return 0; } }'
    $tampered = "$work\tampered.exe"; [IO.File]::WriteAllBytes($tampered, [IO.File]::ReadAllBytes($new) + [byte]0)

    Start-Process $program; [void](Wait-Until 10 { (Find 'GoViet.Tray') -ne 0 })
    Start-Process $program; [void](Wait-Until 10 { (Find 'GoViet.Settings') -ne 0 }); Start-Sleep 1

    $size = New-Object int[] 4
    [void][W]::GetClientRect([W]::GetDlgItem((Find 'GoViet.Settings'), $UPDATE), $size)
    Check 'button has a place in the window' ($size[2] -gt 0 -and $size[3] -gt 0)
    Refused 'no connection' 'kết nối'
    $server = Start-Job -ArgumentList $site, $port {
        param($site, $port)
        $listener = New-Object Net.HttpListener
        $listener.Prefixes.Add("http://localhost:$port/"); $listener.Start()
        while ($true) {
            $context = $listener.GetContext(); $response = $context.Response
            if ($context.Request.Url.AbsolutePath -eq '/stop') { $response.Close(); $listener.Stop(); return }
            $file = Join-Path $site $context.Request.Url.AbsolutePath
            if (Test-Path $file -PathType Leaf) {
                $bytes = [IO.File]::ReadAllBytes($file); $response.ContentLength64 = $bytes.Length
                try { $response.OutputStream.Write($bytes, 0, $bytes.Length) } catch { }
            } else { $response.StatusCode = 404 }
            $response.Close()
        }
    }
    [void](Wait-Until 15 { $c = New-Object Net.Sockets.TcpClient; try { $c.Connect('localhost', $port); $true } catch { } finally { $c.Close() } })

    Refused 'nothing published' 'Chưa có bản'
    Publish '0.1.0' $new; Refused 'same version' 'mới nhất'
    Publish '0.2.0' $new 'other'; Refused 'signed with another key' 'chữ ký'
    Publish '0.2.0' $new; Copy-Item $tampered "$site\download\v0.2.0\go-viet.exe" -Force
    Refused 'program changed after signing' 'chữ ký'
    Publish '0.3.0' $new; Refused 'program is not the version it claims' 'không chạy được'
    Publish '0.2.0' $dead; Refused 'program does not start: rolled back' 'không chạy được'
    Check '      old tray is back' ((Find 'GoViet.Tray') -ne 0)

    Publish '0.2.0' $new; $text = Update-App
    Check 'good update' ($text -match 'Đã cập nhật lên bản 0\.2\.0') "said: $text"
    Check '      file replaced' ((Get-FileHash $program).Hash -eq (Get-FileHash $new).Hash)
    Check '      window shows the version' ([W]::Text((Find 'GoViet.Settings'), $VERSION) -match '0\.2\.0')
    $paths = @(Get-Process go-viet | ForEach-Object Path | Sort-Object -Unique)
    Check '      tray and window run the new file' ((Find 'GoViet.Tray') -ne 0 -and @(Get-Process go-viet).Count -eq 2 -and "$paths" -eq $program) "$paths"
    $left = @(Get-ChildItem $app -File | Where-Object Name -ne 'go-viet.exe').Name
    Check '      nothing left behind' (-not $left) "left: $left"
} finally {
    if ($server) {
        # Stop-Job would wait a long time for the blocked listener.
        try { [void](New-Object Net.WebClient).DownloadString("http://localhost:$port/stop") } catch { }
        [void](Wait-Job $server -Timeout 5); Remove-Job $server -Force
    }
    # Only the copies this script started.
    Get-Process go-viet -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$app\*" } | Stop-Process -Force
    Remove-Item Env:GO_VIET_TEST_*, Env:GO_VIET_SIGNING_KEY -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500
    Remove-Item -Recurse -Force $work
}
"$failures failed"
exit [int]($failures -gt 0)
