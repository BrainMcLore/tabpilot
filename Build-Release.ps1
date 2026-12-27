# Run in PowerShell on Windows with the x64 MSVC Rust toolchain.
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$flags = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $target = 'x86_64-pc-windows-msvc'
    # Keep local paths out of compiled diagnostics and panic locations.
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        "--remap-path-prefix=$PSScriptRoot=tabpilot"
        "--remap-path-prefix=$env:USERPROFILE=home"
    ) -join [char]31
    cargo build --release --locked --target $target --target-dir target/package
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
    $folder = 'dist/TabPilot'
    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    $exe = "$folder/TabPilot.exe"
    Copy-Item -LiteralPath "target/package/$target/release/tabpilot.exe" -Destination $exe
    $version = (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion
    $archive = "dist/TabPilot-$version-Windows-x64.zip"
    $files = @('README.md', 'README.uk.md', 'README.pt-PT.md', 'README.ru.md',
        'web/LICENSE-Lucide.txt', 'web/LICENSE-Manrope.txt', 'docs/remote-en.png',
        'docs/remote-uk.png', 'docs/remote-pt-PT.png', 'docs/remote-ru.png')
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $stream = [IO.File]::Create((Join-Path $PSScriptRoot $archive))
    try {
        $zip = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Create)
        try {
            foreach ($path in @($exe) + $files) {
                $entry = if ($path -eq $exe) { 'TabPilot.exe' } else { $path }
                [IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                    $zip, (Join-Path $PSScriptRoot $path), $entry) | Out-Null
            }
        } finally { $zip.Dispose() }
    } finally { $stream.Dispose() }
    Get-FileHash -LiteralPath $exe, $archive -Algorithm SHA256 |
        ForEach-Object { '{0}  {1}' -f $_.Hash.ToLowerInvariant(), (Split-Path -Leaf $_.Path) } |
        Set-Content -Encoding ascii -LiteralPath 'dist/SHA256SUMS.txt'
    Get-Content -LiteralPath 'dist/SHA256SUMS.txt'
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $flags
    Pop-Location
}
