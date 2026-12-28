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
; Mit /AKTUALISIEREN (aus Lesepult selbst, siehe aktualisierung/einbau.rs) wartet das Setup
; darauf und startet Lesepult danach wieder; siehe [Code].
AppMutex=Lesepult-laeuft
CloseApplications=no
; Deutsch oder Englisch nach der Sprache von Windows; gefragt wird nur, wenn es keine von beiden ist.
; Eine Aktualisierung behält die Sprache der ersten Installation.
ShowLanguageDialog=auto

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[CustomMessages]
de.NochOffen=Es ist noch ein Fenster von Lesepult offen. Bitte schließe es und klicke dann auf „OK“. Mit „Abbrechen“ bleibt die alte Fassung.
en.NochOffen=A Lesepult window is still open. Please close it and then click “OK”. “Cancel” keeps the old version.
de.KiBenutzt=Ein KI-Programm benutzt Lesepult gerade. Bitte beende es (zum Beispiel Claude Desktop) und klicke dann auf „OK“.
en.KiBenutzt=An AI program is currently using Lesepult. Please quit it (for example Claude Desktop) and then click “OK”.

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

[UninstallDelete]
Type: files; Name: "{app}\Lesepult.alt-*.exe"

[Run]
Filename: "{app}\Lesepult.exe"; Description: "{cm:LaunchProgram,Lesepult}"; Flags: nowait postinstall skipifsilent

[Code]
const
  Fenster = 'Lesepult-laeuft';
  // Lesepult im Hintergrund für ein KI-Programm (lesepult --mcp)
  KI = 'Lesepult-ki-laeuft';

var
  Beiseite: String;
  Fertig: Boolean;

function Aktualisieren: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/AKTUALISIEREN') = 0 then
      Result := True;
end;

// Läuft vor der Prüfung von AppMutex: Lesepult schließt sich gerade. Ist es nach 15 Sekunden
// noch da, hat der Nutzer ein zweites Fenster offen.
function InitializeSetup: Boolean;
var
  I: Integer;
begin
  Result := True;
  if not Aktualisieren then
    Exit;
  while Result do
  begin
    for I := 1 to 60 do
    begin
      if not CheckForMutexes(Fenster) then
        Exit;
      Sleep(250);
    end;
    Result := MsgBox(CustomMessage('NochOffen'),
      mbInformation, MB_OKCANCEL) = IDOK;
  end;
end;

// Beiseitegelegte Fassungen, die kein KI-Programm mehr benutzt. Erst wenn die neue liegt:
// Bis dahin kann die eben beiseitegelegte die einzige sein.
procedure Aufraeumen;
var
  Fund: TFindRec;
begin
  if FindFirst(ExpandConstant('{app}\Lesepult.alt-*.exe'), Fund) then
  begin
    repeat
      DeleteFile(ExpandConstant('{app}\') + Fund.Name);
    until not FindNext(Fund);
    FindClose(Fund);
  end;
end;

// Eine laufende Lesepult.exe lässt sich nicht überschreiben, aber umbenennen. Offen kann hier
// nur noch die eines KI-Programms sein; es nimmt die neue nach seinem nächsten Neustart.
procedure CurStepChanged(CurStep: TSetupStep);
var
  Exe: String;
  I: Integer;
begin
  if CurStep = ssInstall then
  begin
    Exe := ExpandConstant('{app}\Lesepult.exe');
    if CheckForMutexes(KI) and FileExists(Exe) then
      for I := 1 to 99 do
      begin
        Beiseite := ExpandConstant('{app}\Lesepult.alt-') + IntToStr(I) + '.exe';
        if not FileExists(Beiseite) and RenameFile(Exe, Beiseite) then
          Break;
        Beiseite := '';
      end;
  end;
  if CurStep = ssPostInstall then
  begin
    Fertig := True;
    Aufraeumen;
  end;
end;

procedure DeinitializeSetup;
var
  Exe: String;
  Code: Integer;
begin
  if not Fertig and (Beiseite <> '') then
  begin
    Exe := ExpandConstant('{app}\Lesepult.exe');
    DeleteFile(Exe);
    RenameFile(Beiseite, Exe);
  end;
  // Neu oder, wenn es nicht ging, die alte Fassung ({app} gibt es dann vielleicht nicht).
  if Aktualisieren then
  begin
    Exe := ExpandConstant('{param:PROGRAMM|{localappdata}\Programs\Lesepult\Lesepult.exe}');
    if Fertig then
      Exe := ExpandConstant('{app}\Lesepult.exe');
    Exec(Exe, '', '', SW_SHOWNORMAL, ewNoWait, Code);
  end;
end;

function InitializeUninstall: Boolean;
begin
  Result := True;
  while Result and CheckForMutexes(KI) do
    Result := SuppressibleMsgBox(CustomMessage('KiBenutzt'),
      mbError, MB_OKCANCEL, IDCANCEL) = IDOK;
end;
