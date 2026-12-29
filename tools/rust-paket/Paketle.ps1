[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Surum,
    [Parameter(Mandatory)][ValidateSet('win-x64', 'win-arm64')][string]$Rid,
    [Parameter(Mandatory)][string]$Derleme,
    [Parameter(Mandatory)][string]$Cikti,
    [string]$Commit = '',
    [string]$Tarih = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ', [Globalization.CultureInfo]::InvariantCulture),
    [string]$Kabuk = '',
    [string]$Kurucu = ''
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($PSVersionTable.PSVersion.Major -lt 7) { throw 'PowerShell 7 gerekir.' }

$depo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$Derleme = (Resolve-Path -LiteralPath $Derleme).Path
$utf8 = [Text.UTF8Encoding]::new($false)
if ($Rid -eq 'win-x64' -and -not $Kabuk) { throw 'win-x64 paketi Windows 11 sag tik uzantisini ister: -Kabuk' }
if ($Kabuk) { $Kabuk = (Resolve-Path -LiteralPath $Kabuk).Path }

$Cikti = [IO.Path]::GetFullPath($Cikti, (Get-Location).Path)
if ((Test-Path -LiteralPath $Cikti) -and (Get-ChildItem -LiteralPath $Cikti -Force | Select-Object -First 1)) {
    throw "Cikti klasoru bos degil: $Cikti"
}
$varlik = (New-Item -ItemType Directory -Force (Join-Path $Cikti 'assets')).FullName
$paket = Join-Path $Cikti 'paket'
$app = (New-Item -ItemType Directory -Force (Join-Path $paket 'app')).FullName
$baslatici = (New-Item -ItemType Directory -Force (Join-Path $paket 'launcher')).FullName

function Satirlar([string]$Kok) {
    [string[]]$dosyalar = [IO.Directory]::GetFiles($Kok, '*', 'AllDirectories') | ForEach-Object {
        [IO.Path]::GetRelativePath($Kok, $_).Replace('\', '/')
    }
    [Array]::Sort($dosyalar, [StringComparer]::Ordinal)
    foreach ($yol in $dosyalar) {
        $tam = Join-Path $Kok $yol
        [ordered]@{
            path   = $yol
            sha256 = (Get-FileHash -LiteralPath $tam -Algorithm SHA256).Hash.ToLowerInvariant()
            size   = (Get-Item -LiteralPath $tam -Force).Length
        }
    }
}

function Arsivle([string]$Klasor, [string]$Ad) {
    [IO.Compression.ZipFile]::CreateFromDirectory($Klasor, (Join-Path $varlik $Ad), 'SmallestSize', $false)
    $Ad
}

Copy-Item -LiteralPath (Join-Path $Derleme 'vidshrink-player.exe') -Destination (Join-Path $app 'VidShrinkPlayer.App.exe')
Copy-Item -LiteralPath (Join-Path $Derleme 'vidshrink.exe') -Destination $app
Copy-Item -LiteralPath (Join-Path $depo 'paylasim-hedefleri.json') -Destination $app
Copy-Item -LiteralPath (Join-Path $Derleme 'VidShrinkPlayer.exe') -Destination $baslatici
if (-not $Kurucu) { $Kurucu = Join-Path $Derleme 'VidShrinkPlayer-Setup.exe' }
Copy-Item -LiteralPath $Kurucu -Destination (Join-Path $baslatici 'Uninstall VidShrink Player.exe')
if ($Kabuk) { Copy-Item -LiteralPath $Kabuk -Destination (Join-Path $baslatici 'shell') -Recurse }

foreach ($exe in Get-ChildItem -LiteralPath $paket -Recurse -Filter *.exe) {
    $bulunan = ($exe.VersionInfo.ProductVersion -split '\+')[0]
    if ($bulunan -ne $Surum) { throw "$($exe.Name) $bulunan surumuyle derlenmis, beklenen $Surum" }
}

[string[]]$adListesi = @(Get-ChildItem -LiteralPath $app -Recurse -File | ForEach-Object {
    [IO.Path]::GetRelativePath($app, $_.FullName).Replace('\', '/')
}) + 'package-files.json'
[Array]::Sort($adListesi, [StringComparer]::Ordinal)
[IO.File]::WriteAllText((Join-Path $app 'package-files.json'), (ConvertTo-Json $adListesi).Replace("`r`n", "`n") + "`n", $utf8)

$kokSatirlari = @(Satirlar $baslatici)
$manifest = [ordered]@{
    version  = $Surum
    commit   = $Commit
    built    = $Tarih
    rid      = $Rid
    files    = @(Satirlar $app)
    launcher = @($kokSatirlari | Where-Object { $_.path -ceq 'VidShrinkPlayer.exe' })
    shell    = @($kokSatirlari | Where-Object { $_.path -cne 'VidShrinkPlayer.exe' })
}
$json = ($manifest | ConvertTo-Json -Depth 5).Replace("`r`n", "`n") + "`n"
[IO.File]::WriteAllText((Join-Path $app 'manifest.json'), $json, $utf8)
[IO.File]::WriteAllText((Join-Path $varlik "manifest-$Rid.json"), $json, $utf8)

$adlar = @(
    Arsivle $app "vidshrink-$Rid.zip"
    "manifest-$Rid.json"
    Arsivle $baslatici "vidshrink-launcher-$Rid.zip"
    Arsivle $paket "vidshrink-update-$Rid.zip"
)
$tasinabilir = Join-Path $Cikti 'tasinabilir'
Copy-Item -LiteralPath $app -Destination $tasinabilir -Recurse
[IO.File]::WriteAllBytes((Join-Path $tasinabilir 'VidShrink.portable'), [byte[]]::new(0))
$adlar += Arsivle $tasinabilir "VidShrink-Portable-$Rid.zip"
if ($Rid -eq 'win-x64') {
    Copy-Item -LiteralPath $Kurucu -Destination (Join-Path $varlik 'VidShrinkPlayer-Setup.exe')
    $adlar += 'VidShrinkPlayer-Setup.exe'
}
$ozetler = foreach ($ad in $adlar) {
    '{0}  {1}' -f (Get-FileHash -LiteralPath (Join-Path $varlik $ad) -Algorithm SHA256).Hash.ToLowerInvariant(), $ad
}
[IO.File]::WriteAllText((Join-Path $varlik "checksums-$Rid.txt"), ($ozetler -join "`n") + "`n", $utf8)
Get-ChildItem -LiteralPath $varlik | ForEach-Object { '{0,10:N2} MB  {1}' -f ($_.Length / 1MB), $_.Name }
