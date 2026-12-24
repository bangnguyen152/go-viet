# Builds dist\GoViet-<version>-portable.zip and prints its SHA-256.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = [regex]::Match((Get-Content -Raw "$root\crates\app\Cargo.toml"), '(?m)^version = "(.+)"').Groups[1].Value

# Without the remapping, file paths with the builder's user name end up in the
# program. The encoded form allows paths that contain spaces.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-C', 'target-feature=+crt-static',
    "--remap-path-prefix=$cargoHome=cargo",
    "--remap-path-prefix=$root=go-viet"
) -join [char]0x1F
$target = "$root\target\package"
try {
    # cmd keeps cargo's progress on stderr from being treated as an error.
    cmd /c "cargo build --release --locked --bins --manifest-path `"$root\Cargo.toml`" --target-dir `"$target`" 2>&1"
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
} finally {
    Remove-Item Env:CARGO_ENCODED_RUSTFLAGS
}

$program = "$target\release\go-viet.exe"
$latin1 = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($program))
$user = [regex]::Escape($env:USERNAME)
$userUtf16 = [regex]::Escape(($env:USERNAME.ToCharArray() -join "`0"))
if ($latin1 -match "(?i)$user|$userUtf16") { throw 'The program contains the local user name.' }
if ($latin1 -match '(?i)vcruntime\d+\.dll|api-ms-win-crt') { throw 'The program needs the Visual C++ runtime.' }

$folder = "$target\GoViet"
if (Test-Path $folder) { Remove-Item -Recurse $folder }
New-Item -ItemType Directory -Force $folder, "$root\dist" | Out-Null
Copy-Item $program $folder
Copy-Item "$root\LICENSE" "$folder\LICENSE.txt"
# Notepad on older Windows needs the BOM and CRLF.
$guide = [IO.File]::ReadAllText("$root\packaging\HUONG-DAN.txt") -replace "`r?`n", "`r`n"
[IO.File]::WriteAllText("$folder\HUONG-DAN.txt", $guide, (New-Object Text.UTF8Encoding $true))

$zip = "$root\dist\GoViet-$version-portable.zip"
Compress-Archive -Path $folder -DestinationPath $zip -Force
Get-FileHash $zip -Algorithm SHA256 | Format-List Path, Hash
