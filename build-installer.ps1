$issPath = "installer.iss"
$content = Get-Content $issPath -Raw

if ($content -match '(?:AppVersion=|#define\s+\w*Version\s+"|Narrator-Setup-)(\d+)\.(\d+)\.(\d+)') {
    $oldVer = "$($matches[1]).$($matches[2]).$($matches[3])"
    $newPatch = [int]$matches[3] + 1
    $newVer = "$($matches[1]).$($matches[2]).$newPatch"
} else {
    Write-Error "Could not find a version number (e.g. 0.5.0) in installer.iss"
    exit 1
}

cargo test
if (-not $?) { exit 1 }

cargo build --release
if (-not $?) { exit 1 }

$updated = $content.Replace($oldVer, $newVer)
Set-Content -Path $issPath -Value $updated -Encoding UTF8 -NoNewline

Write-Host "Packaging Narrator-Setup-$newVer.exe..." -ForegroundColor Cyan
& "C:\Users\S\AppData\Local\Programs\Inno Setup 6\ISCC.exe" $issPath