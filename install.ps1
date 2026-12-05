$ErrorActionPreference = "Stop"
$Repo = "ggarridog01-tech/Vela"
$InstallDir = "$env:LOCALAPPDATA\Programs\Vela"

Write-Host "Buscando última versión de Vela..." -ForegroundColor Cyan
$ApiHost = "https://github.com"
$ApiUrl = "https://$ApiHost/repos/$Repo/releases/latest"
$Release = Invoke-RestMethod -Uri $ApiUrl -Headers @{ "User-Agent" = "Vela-Installer" }

$Asset = $Release.assets | Where-Object { $_.name -like "*windows*.zip" } | Select-Object -First 1
$HashAsset = $Release.assets | Where-Object { $_.name -like "*SHA256*" } | Select-Object -First 1

if (-not $Asset) {
    throw "No se encontró el archivo compilado para Windows en el último Release."
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
$ZipPath = "$env:TEMP\vela.zip"

Write-Host "Descargando $($Asset.name)..." -ForegroundColor Cyan
Invoke-WebRequest -Uri $Asset.browser_download_url -OutFile $ZipPath

if ($HashAsset) {
    $HashPath = "$env:TEMP\vela.sha256"
    Invoke-WebRequest -Uri $HashAsset.browser_download_url -OutFile $HashPath
    $ExpectedLine = Get-Content $HashPath | Where-Object { $_ -like "*$($Asset.name)*" } | Select-Object -First 1
    if ($ExpectedLine) {
        $ExpectedHash = $ExpectedLine.Split(" ")[0].Trim().ToUpper()
        $ActualHash = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToUpper()
        if ($ExpectedHash -ne $ActualHash) {
            throw "Error de seguridad: El hash SHA-256 no coincide."
        }
        Write-Host "Verificación SHA-256 correcta." -ForegroundColor DarkGreen
    }
}

Expand-Archive -Path $ZipPath -DestinationPath $InstallDir -Force

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath -notlike "*$InstallDir*") {
    [Environment]::SetEnvironmentVariable("Path", "$UserPath;$InstallDir", "User")
}

Write-Host "Vela instalado correctamente en $InstallDir." -ForegroundColor Green
Write-Host "Reinicia tu terminal y ejecuta 'vela --help' para comenzar." -ForegroundColor Cyan
