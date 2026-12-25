; Vein Windows Installer (Inno Setup 6)
; Parameterized via:
;   /DAppVersion=0.6.0
;   /DStageDir=C:\path\to\staged\files
;   /DOutputDir=C:\path\to\dist
;   /DIconFile=C:\path\to\packaging\vein.ico

#ifndef AppVersion
  #define AppVersion "0.6.0"
#endif
#ifndef StageDir
  #define StageDir "..\dist\stage"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif
#ifndef IconFile
  #define IconFile "vein.ico"
#endif

[Setup]
AppId={{8E9F4C6A-7B2D-4C8E-9A5F-3D1E8B7C2A41}
AppName=Vein
AppVersion={#AppVersion}
AppVerName=Vein {#AppVersion}
AppPublisher=Vein
AppPublisherURL=https://vein.luxus.ai
AppSupportURL=https://github.com/luxus/vein/issues
AppUpdatesURL=https://github.com/luxus/vein/releases
DefaultDirName={autopf}\Vein
DefaultGroupName=Vein
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=vein-{#AppVersion}-windows-x86_64-setup
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
SetupIconFile={#IconFile}
UninstallDisplayIcon={app}\vein.ico
UninstallDisplayName=Vein — PoE 2 Price Checker
CloseApplications=force
CloseApplicationsFilter=vein.exe,vein-chrome-sync.exe
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Additional shortcuts:"
Name: "autostart"; Description: "Start Vein automatically when Windows starts"; GroupDescription: "Startup:"; Flags: unchecked

[Files]
Source: "{#StageDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#IconFile}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Vein\Vein"; Filename: "{app}\vein.exe"; IconFilename: "{app}\vein.ico"; Comment: "Path of Exile 2 Price Checker"
Name: "{autoprograms}\Vein\Uninstall Vein"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Vein"; Filename: "{app}\vein.exe"; IconFilename: "{app}\vein.ico"; Comment: "Path of Exile 2 Price Checker"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Vein"; ValueData: """{app}\vein.exe"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\vein.exe"; Description: "Launch Vein"; Flags: nowait postinstall skipifsilent
Filename: "{app}\vein.exe"; Flags: nowait skipifnotsilent; Check: ShouldAutoLaunchSilent

[Code]
procedure StopRunningVein();
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM vein.exe /T', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM vein-chrome-sync.exe /T', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRunningVein();
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  StopRunningVein();
  Result := True;
end;

function ShouldAutoLaunchSilent(): Boolean;
begin
  Result := ExpandConstant('{param:NORUN|0}') <> '1';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  AppDataDir: String;
  LocalDataDir: String;
begin
  if (CurUninstallStep = usPostUninstall) and (not UninstallSilent()) then
  begin
    AppDataDir := ExpandConstant('{userappdata}\vein');
    LocalDataDir := ExpandConstant('{localappdata}\vein');
    if DirExists(AppDataDir) or DirExists(LocalDataDir) then
    begin
      if MsgBox(
        'Do you also want to remove Vein user settings, saved credentials, and cached economy data?' + #13#10 + #13#10 +
        AppDataDir + #13#10 + LocalDataDir,
        mbConfirmation,
        MB_YESNO or MB_DEFBUTTON2
      ) = IDYES then
      begin
        DelTree(AppDataDir, True, True, True);
        DelTree(LocalDataDir, True, True, True);
      end;
    end;
  end;
end;
