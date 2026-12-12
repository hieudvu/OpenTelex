# Build the Windows app into windows\dist\<arch>: OpenTelex.exe and the settings window.
# Needs Rust, the .NET 10 SDK and Visual Studio Build Tools (C++).
#   -Version 3.0.1   a release: this version on both exes, no key log (default: the version in
#                    Cargo.toml, with the DevTools key log in %APPDATA%\OpenTelex\Logs)
#   -Zip             also make windows\dist\OpenTelex-<version>-windows-<arch>.zip (+ .sha256)
param(
    [ValidateSet('arm64', 'x64')][string]$Arch = $(if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'arm64' } else { 'x64' }),
    [ValidatePattern('^\d+\.\d+\.\d+(-beta\.\d+)?$')][string]$Version,
    [switch]$Zip
)
$ErrorActionPreference = 'Stop'
# every path from this folder: the caller's folder stays as it was (CI runs this twice)
$root = $PSScriptRoot

$features = @()
if (-not $Version) {
    $features = @('--features', 'devtools')
    $Version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
}
$target = if ($Arch -eq 'arm64') { 'aarch64-pc-windows-msvc' } else { 'x86_64-pc-windows-msvc' }
$dist = Join-Path $root "dist\$Arch"
if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }

$env:OPENTELEX_VERSION = $Version
cargo build --release --target $target --manifest-path "$root\Cargo.toml" @features
if ($LASTEXITCODE) { exit $LASTEXITCODE }

# Native AOT looks for the C++ linker with vswhere
$env:PATH += ";${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer"
dotnet publish "$root\settings\OpenTelex.Settings.csproj" -c Release -r "win-$Arch" -p:Platform=$Arch "-p:Version=$Version" -o "$dist\settings"
if ($LASTEXITCODE) { exit $LASTEXITCODE }

Copy-Item "$root\target\$target\release\OpenTelex.exe" $dist
Get-ChildItem "$dist\settings" -Filter *.pdb | Remove-Item
$size = (Get-ChildItem $dist -Recurse -File | Measure-Object Length -Sum).Sum / 1MB
"Built $dist, version $Version{1} ({0:N0} MB)" -f $size, $(if ($features) { ', key log on' } else { '' })

if ($Zip) {
    # unzips to one OpenTelex folder: OpenTelex.exe next to settings\
    $staging = Join-Path $root "dist\zip-$Arch"
    if (Test-Path $staging) { Remove-Item -Recurse -Force $staging }
    New-Item -ItemType Directory "$staging\OpenTelex" | Out-Null
    Copy-Item "$dist\*" "$staging\OpenTelex" -Recurse
    $archive = Join-Path $root "dist\OpenTelex-$Version-windows-$Arch.zip"
    if (Test-Path $archive) { Remove-Item $archive }
    Compress-Archive -Path "$staging\OpenTelex" -DestinationPath $archive -CompressionLevel Optimal
    Remove-Item -Recurse -Force $staging
    $hash = (Get-FileHash $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    # the same "<hash>  <name>" line as shasum, so `sha256sum -c` works on it
    [IO.File]::WriteAllText("$archive.sha256", "$hash  $(Split-Path $archive -Leaf)`n")
    "Zipped $archive ({0:N0} MB)" -f ((Get-Item $archive).Length / 1MB)
}
