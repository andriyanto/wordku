<#
.SYNOPSIS
  Package WordKu as an MSIX for the Microsoft Store.

.DESCRIPTION
  Produces $env:DIST (default: dist/release)\wordku-<version>-windows-<arch>-store.msix from a portable
  zip of WordKu, so the Store gets the same programs as the MSI and nothing is compiled here.
  Version and architecture are read from the program itself.

  The package is not signed: the Store signs it after certification. Without a signature Windows
  doesn't install it by double-click; README.md in this folder says how to try it.

  Needs the Windows SDK (makeappx.exe, makepri.exe).

.EXAMPLE
  pwsh packaging/msix/package.ps1 -Portable dist/release/wordku-2.1.0-windows-x64-portable.zip
#>
param(
  # The portable zip that packaging/windows/package.ps1 makes, or the folder it unpacks to.
  [Parameter(Mandatory = $true)] [string] $Portable
)
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Dist = if ($env:DIST) { $env:DIST } else { Join-Path $Root 'dist\release' }
$Work = Join-Path $(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root 'target' }) 'msix-package'

function Invoke-Native([string] $What, [scriptblock] $Block) {
  Write-Output "==> $What"
  & $Block
  if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

# A Windows SDK tool: from PATH (a developer prompt), else the newest installed SDK's.
function Find-SdkTool([string] $Name) {
  $onPath = Get-Command $Name -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($onPath) { return $onPath.Source }
  $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
  $found = Get-ChildItem -Path (Join-Path $kits "10.*\x64\$Name") -File -ErrorAction SilentlyContinue |
    Sort-Object { [version] $_.Directory.Parent.Name } | Select-Object -Last 1
  if (-not $found) { throw "$Name not found: install the Windows SDK" }
  return $found.FullName
}
$MakeAppx = Find-SdkTool 'makeappx.exe'
$MakePri = Find-SdkTool 'makepri.exe'

# ---- the programs ------------------------------------------------------------------------------
Remove-Item -Recurse -Force $Work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Dist, $Work | Out-Null
$Source = (Resolve-Path -LiteralPath $Portable).Path
if (Test-Path -LiteralPath $Source -PathType Leaf) {
  $unpacked = Join-Path $Work 'portable'
  Expand-Archive -LiteralPath $Source -DestinationPath $unpacked
  $Source = $unpacked
}
# The zip holds one folder; take the folder the program is in.
$exe = @(Get-ChildItem -LiteralPath $Source -Recurse -File -Filter 'wordku.exe')
if ($exe.Count -ne 1) { throw "expected one wordku.exe in $Portable, found $($exe.Count)" }
$App = $exe[0].Directory.FullName
if (-not (Test-Path -LiteralPath (Join-Path $App 'wordku-cli.exe'))) { throw 'wordku-cli.exe is missing: the AI Agent needs it' }

function Get-PeArch([string] $Path) {
  $bytes = [System.IO.File]::ReadAllBytes($Path)
  $machine = [BitConverter]::ToUInt16($bytes, [BitConverter]::ToInt32($bytes, 0x3C) + 4)
  switch ($machine) {
    0x8664 { return 'x64' }
    0xAA64 { return 'arm64' }
    default { throw "$Path is for machine 0x$('{0:X}' -f $machine); the Store package is x64 or arm64" }
  }
}
$Arch = Get-PeArch (Join-Path $App 'wordku.exe')
if ((Get-PeArch (Join-Path $App 'wordku-cli.exe')) -ne $Arch) { throw 'wordku.exe and wordku-cli.exe are for different architectures' }
$Product = (Get-Item -LiteralPath (Join-Path $App 'wordku.exe')).VersionInfo.ProductVersion
# Package versions are numeric; the Store keeps the fourth part for itself.
if ($Product -notmatch '^\s*([1-9]\d*\.\d+\.\d+)') { throw "wordku.exe has no usable version: '$Product'" }
$Version = $Matches[1]
Write-Output "WordKu $Version for the Microsoft Store, $Arch"

# ---- the package's folder ----------------------------------------------------------------------
$Stage = Join-Path $Work $Arch
New-Item -ItemType Directory -Force -Path $Stage | Out-Null
Copy-Item -Path (Join-Path $App '*') -Destination $Stage -Recurse
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Assets') -Destination $Stage -Recurse
$manifest = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'AppxManifest.xml.in'))
$manifest = $manifest.Replace('Version="@VERSION@.0"', "Version=`"$Version.0`"").Replace('ProcessorArchitecture="@ARCH@"', "ProcessorArchitecture=`"$Arch`"")
[System.IO.File]::WriteAllText((Join-Path $Stage 'AppxManifest.xml'), $manifest, [System.Text.UTF8Encoding]::new($false))

# resources.pri is the index by which Windows picks a logo's size; without it only the plain names
# are found. The default configuration splits it into files per language and scale, which are for
# bundles: one file is wanted here.
$config = Join-Path $Work 'priconfig.xml'
Invoke-Native 'makepri createconfig' { & $MakePri createconfig /cf $config /dq en-US /o }
$xml = [xml] (Get-Content -Raw -LiteralPath $config)
$packaging = $xml.SelectSingleNode('/resources/packaging')
if ($packaging) { [void] $packaging.ParentNode.RemoveChild($packaging) }
$xml.Save($config)
Invoke-Native 'makepri new' { & $MakePri new /pr $Stage /cf $config /mn (Join-Path $Stage 'AppxManifest.xml') /of (Join-Path $Stage 'resources.pri') /o }

# ---- the package -------------------------------------------------------------------------------
# makeappx checks the manifest against its schema and that every file it names is there.
$Msix = Join-Path $Dist "wordku-$Version-windows-$Arch-store.msix"
Invoke-Native 'makeappx pack' { & $MakeAppx pack /d $Stage /p $Msix /o }
Write-Output "To try it without a signature: Add-AppxPackage -Register '$(Join-Path $Stage 'AppxManifest.xml')'"
Get-Item -LiteralPath $Msix | Format-Table Name, Length
