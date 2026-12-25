; Installationsprogramm für Windows (Inno Setup 6): Lesepult-Setup.exe.
;   iscc /DVersion=0.2.1 packaging\windows\lesepult.iss  → target\Lesepult-Setup.exe
; Erwartet target\release\lesepult.exe. Installiert nur für die angemeldete Person (keine
; Administratorrechte). Das Deinstallieren entfernt nur das Programm: Einstellungen
; (%APPDATA%\Lesepult), Arbeitskopien (%LOCALAPPDATA%\Lesepult) und die Projekte bleiben.

#ifndef Version
  #error Version fehlt: iscc /DVersion=x.y.z
#endif

[Setup]
; Nie ändern: Daran erkennt Windows eine neue Fassung desselben Programms; auch
; lesepult-starten.bat sucht danach.
AppId={{148303E5-8649-41C0-ABB8-20ACFB6D75DC}
AppName=Lesepult
AppVersion={#Version}
AppVerName=Lesepult {#Version}
AppPublisher=Lesepult
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\Lesepult
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
DisableReadyPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SourceDir=..\..
OutputDir=target
OutputBaseFilename=Lesepult-Setup
SetupIconFile=packaging\windows\lesepult.ico
UninstallDisplayIcon={app}\Lesepult.exe
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
; Läuft Lesepult noch, bitten Installation und Deinstallation darum, es zu schließen (Name
; aus crates/lesepult-app/src/main.rs). Selbst schließen sie es nicht: Es soll vorher
; speichern, und Windows erreicht mit seinem automatischen Schließen das Fenster nicht.
AppMutex=Lesepult-laeuft
CloseApplications=no

[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[Tasks]
Name: "schreibtisch"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "target\release\lesepult.exe"; DestDir: "{app}"; DestName: "Lesepult.exe"; Flags: ignoreversion
Source: "crates\gestalt\assets\fonts\OFL.txt"; DestDir: "{app}"; DestName: "OFL-Schriften.txt"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "packaging\FREMDLIZENZEN.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Lesepult"; Filename: "{app}\Lesepult.exe"
Name: "{autodesktop}\Lesepult"; Filename: "{app}\Lesepult.exe"; Tasks: schreibtisch

[Run]
Filename: "{app}\Lesepult.exe"; Description: "{cm:LaunchProgram,Lesepult}"; Flags: nowait postinstall skipifsilent
