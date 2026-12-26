# Installe, lance, photographie puis désinstalle. Réservé à une machine jetable.
param([Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$Shot)
$ErrorActionPreference = 'Stop'
function Assert($ok, $text) { if (-not $ok) { throw $text } }

$p = Start-Process $Setup '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/TASKS=desktopicon' -PassThru -Wait
Assert ($p.ExitCode -eq 0) "installation : code $($p.ExitCode)"
$dir = "$env:LOCALAPPDATA\Programs\RMoney"
$exe = "$dir\RMoney.exe"
$link = "$([Environment]::GetFolderPath('Desktop'))\RMoney.lnk"
Assert (Test-Path $exe) 'exécutable absent'
Assert (Test-Path $link) 'raccourci du bureau absent'

$app = Start-Process $exe -PassThru
Start-Sleep 12
Assert (-not $app.HasExited) "arrêt au lancement : code $($app.ExitCode)"
$app.CloseMainWindow() | Out-Null
Assert ($app.WaitForExit(15000)) 'la fenêtre ne se ferme pas'
$data = "$env:LOCALAPPDATA\RMoney"
Assert (Test-Path "$data\rmoney.db") 'base absente'

$app = Start-Process $exe '--check' -PassThru -Wait
Assert ($app.ExitCode -eq 0) 'autocontrôle : une page ou l''import ne fonctionne pas'

# Assistant de premier démarrage de Windows, sur les machines ARM de GitHub.
Stop-Process -Name WWAHost, UserOOBEBroker, WebExperienceHostApp -Force -ErrorAction SilentlyContinue
(New-Object -ComObject Shell.Application).MinimizeAll()
$app = Start-Process $exe '--demo' -PassThru
Start-Sleep 12
Assert (-not $app.HasExited) 'arrêt en démonstration'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$image = New-Object System.Drawing.Bitmap $area.Width, $area.Height
[System.Drawing.Graphics]::FromImage($image).CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
$image.Save($Shot)
$app.CloseMainWindow() | Out-Null
Assert ($app.WaitForExit(15000)) 'la démonstration ne se ferme pas'

$p = Start-Process "$dir\unins000.exe" '/VERYSILENT', '/SUPPRESSMSGBOXES' -PassThru -Wait
Start-Sleep 3
Assert (-not (Test-Path $exe)) 'exécutable encore présent'
Assert (-not (Test-Path $link)) 'raccourci encore présent'
Assert (Test-Path "$data\rmoney.db") 'données effacées par la désinstallation'
'Installation, lancement et désinstallation réussis.'
