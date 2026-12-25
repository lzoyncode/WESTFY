param(
    [string]$Repo = "lzoyncode/WESTFY",
    [switch]$SetupOnly,
    [switch]$NoBuild
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = (Select-String '^version = "([^"]+)"' "$root/Cargo.toml").Matches[0].Groups[1].Value
if (-not $NoBuild) {
    if (-not [string]::IsNullOrWhiteSpace($Repo)) {
        $env:WESTFY_GITHUB_REPO = $Repo
    }
    Push-Location $root
    try {
        cargo build --release --workspace
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally {
        Pop-Location
    }
}
$out = New-Item -ItemType Directory -Force -Path "$root/dist/windows"
$portable = Join-Path $out "WESTFY-$version-windows-x86_64.exe"
$setup = Join-Path $out "WESTFY-$version-windows-x86_64-Setup.exe"
Copy-Item "$root/target/release/WESTFY.exe" $setup -Force
# Setup removes this trailer when it installs the portable payload or during in-app updates.
[IO.File]::AppendAllText($setup, "WESTFY.Setup.v1", [Text.Encoding]::ASCII)

if ($SetupOnly) {
    if (Test-Path $portable) {
        Remove-Item $portable -Force
    }
    $hashFiles = @($setup)
} else {
    Copy-Item "$root/target/release/WESTFY.exe" $portable -Force
    $hashFiles = @($portable, $setup)
}

$lines = foreach ($f in $hashFiles) {
    $hash = (Get-FileHash -Algorithm SHA256 -Path $f).Hash.ToLowerInvariant()
    "$hash  $(Split-Path -Leaf $f)"
}
$sumsPath = Join-Path $out "SHA256SUMS.txt"
[IO.File]::WriteAllText($sumsPath, ($lines -join "`n") + "`n", [Text.Encoding]::ASCII)
Get-Item ($hashFiles + $sumsPath)