[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Cikti,
    [string]$AracTakimi = ''
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$depo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$proje = Join-Path $depo 'src/VidShrink.ShellExtension'
$msbuild = (Get-Command msbuild -ErrorAction Ignore)?.Source
if (-not $msbuild) {
    $msbuild = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -find 'MSBuild\**\Bin\MSBuild.exe' | Select-Object -First 1
}
$ek = @(if ($AracTakimi) { "/p:PlatformToolset=$AracTakimi" })
& $msbuild (Join-Path $proje 'VidShrink.ShellExtension.vcxproj') /p:Configuration=Release /p:Platform=x64 /v:minimal /nologo @ek
if ($LASTEXITCODE -ne 0) { throw "msbuild $LASTEXITCODE ile bitti" }

$Cikti = [IO.Path]::GetFullPath($Cikti, (Get-Location).Path)
$simgeler = (New-Item -ItemType Directory -Force (Join-Path $Cikti 'Assets')).FullName
Copy-Item -LiteralPath (Join-Path $proje 'x64/Release/VidShrink.ShellExtension.dll') -Destination $Cikti
Copy-Item -LiteralPath (Join-Path $proje 'AppxManifest.template.xml') -Destination $Cikti

Add-Type -AssemblyName System.Drawing
$kaynak = [Drawing.Image]::FromFile((Join-Path $depo 'src/VidShrink.App/Assets/VidShrink.png'))
foreach ($oge in @(@('StoreLogo.png', 50), @('Square150x150Logo.png', 150), @('Square44x44Logo.png', 44))) {
    $resim = [Drawing.Bitmap]::new($oge[1], $oge[1])
    $cizim = [Drawing.Graphics]::FromImage($resim)
    $cizim.DrawImage($kaynak, 0, 0, $oge[1], $oge[1])
    $resim.Save((Join-Path $simgeler $oge[0]), [Drawing.Imaging.ImageFormat]::Png)
    $cizim.Dispose()
    $resim.Dispose()
}
$kaynak.Dispose()
