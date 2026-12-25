# Probe der Installationsdatei in der CI (nicht auf einem Rechner mit eigenem Lesepult
# ausführen: sie installiert und deinstalliert das Programm).
#   packaging\windows\proben.ps1 -Setup target\Lesepult-Setup.exe -Version 0.1.0
param(
  [Parameter(Mandatory)] [string] $Setup,
  [Parameter(Mandatory)] [string] $Version
)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Nur für die CI.' }

function Pruefen([bool] $gut, [string] $was) {
  if (-not $gut) { throw "Fehlgeschlagen: $was" }
  Write-Host "ok: $was"
}
function Ausfuehren([string] $programm, [string[]] $werte) {
  $p = Start-Process -FilePath $programm -ArgumentList $werte -Wait -PassThru
  Pruefen ($p.ExitCode -eq 0) "$(Split-Path -Leaf $programm) $werte"
}
# Das Fenster wird über seinen Titel gesucht: `MainWindowHandle` trifft bei Lesepult ein
# unsichtbares Hilfsfenster ohne Titel, das vom Schließen nichts weiß.
Add-Type -Namespace Probe -Name Fenster -MemberDefinition @'
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(IntPtr klasse, string titel);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr fenster, out uint prozess);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr fenster, uint nachricht, IntPtr w, IntPtr l);
'@
function FensterSuchen {
  foreach ($i in 1..60) {
    $f = [Probe.Fenster]::FindWindowW([IntPtr]::Zero, 'Lesepult')
    if ($f -ne [IntPtr]::Zero) { return $f }
    Start-Sleep 1
  }
  throw 'Fehlgeschlagen: kein Fenster „Lesepult“'
}
function Bildschirmfoto([string] $name) {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bild = [Drawing.Bitmap]::new($b.Width, $b.Height)
  $g = [Drawing.Graphics]::FromImage($bild)
  $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
  $bild.Save((Join-Path $env:RUNNER_TEMP "probe-$name.png"))
}
# Startet Lesepult über $start, wartet auf das Fenster, schließt es wie über das Kreuz.
function StartenUndSchliessen([scriptblock] $start, [string] $was) {
  & $start
  $f = FensterSuchen
  $nr = [uint32] 0
  $null = [Probe.Fenster]::GetWindowThreadProcessId($f, [ref] $nr)
  $p = Get-Process -Id $nr
  $null = $p.Handle # sonst kennt PowerShell den ExitCode nicht
  Pruefen ($p.Path -eq $programm) "$was öffnet das Fenster der installierten Fassung"
  Start-Sleep 5
  Pruefen (-not $p.HasExited) "$was läuft"
  Bildschirmfoto ($was -replace '[^A-Za-z]', '')
  Pruefen ([Probe.Fenster]::PostMessageW($f, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)) 'WM_CLOSE geschickt'
  Pruefen ($p.WaitForExit(30000)) "$was endet nach dem Schließen"
  Pruefen ($p.ExitCode -eq 0) "ExitCode $($p.ExitCode)"
}

# Daten, die das Deinstallieren überstehen müssen
$einstellungen = Join-Path $env:APPDATA 'Lesepult\einstellungen.json'
$notfassung = Join-Path $env:APPDATA 'Lesepult\notablage\probe.txt'
$arbeit = Join-Path $env:LOCALAPPDATA 'Lesepult\arbeit\probe.txt'
foreach ($d in $notfassung, $arbeit) {
  $null = New-Item -ItemType Directory -Force (Split-Path $d)
  Set-Content $d 'bleibt'
}
Set-Content $einstellungen '{"schriftgroesse": 17}'

$programm = Join-Path $env:LOCALAPPDATA 'Programs\Lesepult\Lesepult.exe'
$menue = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Lesepult.lnk'
$schalter = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'
# /CURRENTUSER ist die Vorgabe (PrivilegesRequired=lowest)
Ausfuehren (Resolve-Path $Setup) $schalter
Pruefen (Test-Path $programm) 'installiert ohne Administratorrechte im Benutzerordner'
Pruefen (Test-Path $menue) 'Eintrag im Startmenü'
Pruefen ((Get-Item $programm).VersionInfo.ProductName -eq 'Lesepult') 'Versionsangaben im Programm'

# Fremde Bibliotheken: nichts, was auf einem frischen Windows fehlt
$roh = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($programm))
Pruefen (-not ($roh -match '(?i)vcruntime\d+\.dll|msvcp\d+\.dll')) 'braucht kein Visual C++ Redistributable'

$aus = Join-Path $env:RUNNER_TEMP 'version.txt'
$p = Start-Process $programm '--version' -Wait -PassThru -RedirectStandardOutput $aus
Pruefen ($p.ExitCode -eq 0) '--version endet ohne Fehler'
Pruefen ((Get-Content $aus -Raw).Trim() -eq "Lesepult $Version") "--version nennt $Version"

StartenUndSchliessen { Start-Process $programm } 'Lesepult.exe'
StartenUndSchliessen { Start-Process $menue } 'Startmenü'
# Gehört zur alten Python-App und fehlt im öffentlichen Repository.
$bat = Join-Path $PSScriptRoot '..\..\lesepult-starten.bat'
if (Test-Path $bat) {
  StartenUndSchliessen { Start-Process (Resolve-Path $bat) -WindowStyle Hidden } 'lesepult-starten.bat'
}

# Läuft Lesepult, ändert die Installation nichts und schließt es nicht (still: Abbruch;
# mit Fenstern: Bitte, Lesepult zu schließen).
$p = Start-Process $programm -PassThru
$f = FensterSuchen
$q = Start-Process (Resolve-Path $Setup) $schalter -Wait -PassThru
Pruefen ($q.ExitCode -ne 0) "Installation bricht ab, solange Lesepult läuft (ExitCode $($q.ExitCode))"
$q = Start-Process (Join-Path (Split-Path $programm) 'unins000.exe') $schalter -Wait -PassThru
Pruefen ((Test-Path $programm) -and (Test-Path $menue)) "Deinstallation ebenso (ExitCode $($q.ExitCode))"
Pruefen (-not $p.HasExited) 'Lesepult läuft weiter'
$null = [Probe.Fenster]::PostMessageW($f, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
Pruefen ($p.WaitForExit(30000)) 'Lesepult geschlossen'

# Darüber installieren (neue Fassung), dann entfernen
Ausfuehren (Resolve-Path $Setup) $schalter
Ausfuehren (Join-Path (Split-Path $programm) 'unins000.exe') $schalter
foreach ($i in 1..20) { if (-not (Test-Path $programm)) { break }; Start-Sleep 1 }
Pruefen (-not (Test-Path (Split-Path $programm))) 'Programmordner entfernt'
Pruefen (-not (Test-Path $menue)) 'Startmenü-Eintrag entfernt'
foreach ($d in $einstellungen, $notfassung, $arbeit) { Pruefen (Test-Path $d) "bleibt: $d" }
Pruefen ((Get-Content $einstellungen -Raw) -match '"schriftgroesse":\s*17') 'Einstellungen unverändert'
