# Builds dist\DynamicIslandSetup-<version>.exe with the island in Rust:   pwsh setup\build-rust.ps1
# The same installer as for version 1, which it replaces in the same place. -Exe: a skerry.exe that is already built.
param([string]$Out = "$PSScriptRoot\..\dist", [string]$Exe)
$ErrorActionPreference = 'Stop'
$rust = "$PSScriptRoot\..\rust"
$version = [regex]::Match((Get-Content "$rust\Cargo.toml" -Raw), '(?m)^version = "([\d.]+)"').Groups[1].Value
$work = Join-Path ([IO.Path]::GetTempPath()) "island-setup-$PID"
$files = "$work\files"
New-Item -ItemType Directory -Force $files, $Out | Out-Null
try {
    if (-not $Exe) {
        & 'C:\Program Files\Git\bin\bash.exe' "$rust/build.sh" build
        if ($LASTEXITCODE) { throw 'The island did not build' }
        $Exe = "$(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$rust\target" })\x86_64-pc-windows-gnullvm\release\skerry.exe"
    }
    Copy-Item $Exe "$files\DynamicIsland.exe"

    $fx = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
    $icon = "$PSScriptRoot\..\DynamicIsland\Assets\island.ico"
    $flags = '/nologo', '/optimize+', '/target:winexe', '/platform:x64', '/codepage:65001', "/win32icon:$icon", "/win32manifest:$PSScriptRoot\setup.manifest",
        "/r:$fx\WPF\PresentationFramework.dll", "/r:$fx\WPF\PresentationCore.dll", "/r:$fx\WPF\WindowsBase.dll", "/r:$fx\System.Xaml.dll", "/r:$fx\System.IO.Compression.dll"
    $about = "$work\about.cs"
    "[assembly: System.Reflection.AssemblyVersion(""$version.0"")] [assembly: System.Reflection.AssemblyFileVersion(""$version.0"")]" | Set-Content $about

    # The icon, the version and the manifest: Windows' compiler puts them into an empty program, and from there they go into the island
    $empty = "$work\empty.cs"
    "[assembly: System.Reflection.AssemblyTitle(""Dynamic Island"")] [assembly: System.Reflection.AssemblyProduct(""Dynamic Island for Windows"")] class P { static void Main() { } }" | Set-Content $empty
    & "$fx\csc.exe" /nologo /target:winexe "/win32icon:$icon" "/win32manifest:$PSScriptRoot\..\DynamicIsland\app.manifest" "/out:$work\DynamicIsland.exe" $empty $about
    if ($LASTEXITCODE) { throw 'The icon and version could not be made' }
    Add-Type -Path "$PSScriptRoot\Resources.cs"
    $moved = [Resources]::Copy("$work\DynamicIsland.exe", "$files\DynamicIsland.exe")
    if ($moved -lt 4 -or (Get-Item "$files\DynamicIsland.exe").VersionInfo.FileVersion -ne "$version.0") { throw 'The icon and version did not arrive' }

    & "$fx\csc.exe" @flags "/out:$files\Uninstall.exe" "$PSScriptRoot\Setup.cs" $about
    if ($LASTEXITCODE) { throw 'The uninstaller did not build' }

    # Nothing that goes out may name the folders of whoever builds it
    foreach ($f in Get-ChildItem $files -Recurse -File) {
        $b = [IO.File]::ReadAllBytes($f.FullName)
        foreach ($e in [Text.Encoding]::UTF8, [Text.Encoding]::Unicode) {
            if ([Text.Encoding]::Latin1.GetString($b).Contains([Text.Encoding]::Latin1.GetString($e.GetBytes("\$env:USERNAME\")), 'OrdinalIgnoreCase')) { throw "$($f.Name) holds your user name" }
        }
    }

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::CreateFromDirectory($files, "$work\island.zip", [IO.Compression.CompressionLevel]::SmallestSize, $false)
    (Get-FileHash "$work\island.zip" -Algorithm SHA256).Hash | Set-Content "$work\island.sha256"
    $version | Set-Content "$work\version.txt"
    $setup = "$Out\DynamicIslandSetup-$version.exe"
    & "$fx\csc.exe" @flags "/out:$setup" "/res:$work\island.zip,island.zip" "/res:$work\island.sha256,island.sha256" "/res:$work\version.txt,version.txt" "$PSScriptRoot\Setup.cs" $about
    if ($LASTEXITCODE) { throw 'The installer did not build' }
    '{0}  {1:0.0} MB, {2:0.0} MB installed' -f (Split-Path $setup -Leaf), ((Get-Item $setup).Length / 1MB), ((Get-ChildItem $files -Recurse -File | Measure-Object Length -Sum).Sum / 1MB)
}
finally { Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue }
