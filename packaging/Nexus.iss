#ifndef PayloadDir
  #define PayloadDir "..\.local\installer-payload"
#endif
#ifndef AppVersion
  #error AppVersion must be supplied by scripts/build-installer.ps1
#endif

[Setup]
AppId={{39B4D931-4C96-4C13-AF87-68D1860E4977}
AppName=Warframe Nexus
AppVersion={#AppVersion}
AppVerName=Warframe Nexus {#AppVersion}
AppPublisher=Nexus Community
DefaultDirName={localappdata}\Programs\Warframe Nexus
DefaultGroupName=Warframe Nexus
DisableProgramGroupPage=yes
DisableWelcomePage=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0.19041
OutputDir=..\.local\installer-engine
OutputBaseFilename=NexusEngine
SetupMutex=NexusInstallationEngine
SetupIconFile=..\assets\icons\nexus.ico
UninstallDisplayIcon={app}\nexus-desktop.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern dark windows11 hidebevels includetitlebar
WizardBackColor=#10151c
WizardImageBackColor=#10151c
WizardImageFile=artwork\sidebar.png
WizardSmallImageFile=artwork\header.png
WizardSizePercent=118
SetupLogging=yes
CloseApplications=yes
CloseApplicationsFilter=nexus-desktop.exe
RestartApplications=no
UninstallDisplayName=Warframe Nexus
VersionInfoDescription=Warframe Nexus Setup
VersionInfoProductName=Warframe Nexus
VersionInfoVersion={#AppVersion}.0
LicenseFile=..\LICENSE

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
russian.LaunchNexus=Запустить Warframe Nexus
english.LaunchNexus=Launch Warframe Nexus
russian.DesktopIcon=Создать ярлык на рабочем столе
english.DesktopIcon=Create a desktop shortcut
russian.Welcome=Твоя следующая цель — ближе.
english.Welcome=Your next objective — closer.
russian.WelcomeBody=Мастер установит Warframe Nexus на этот компьютер.%n%nЭнциклопедия, реликвии, Market и конструктор билдов — в одном приложении.%n%nКаталог предметов включён. Для новых фото, цен и состояния мира понадобится интернет.
english.WelcomeBody=This wizard will install Warframe Nexus on your computer.%n%nEncyclopedia, relics, Market and a build editor in one application.%n%nThe item catalog is included. New images, prices and world state require Internet.
russian.ReadyNote=Твои данные и билды сохраняются при обновлении и удалении приложения.
english.ReadyNote=Your data and builds are preserved when updating or uninstalling the application.
russian.Finished=Добро пожаловать в Nexus
english.Finished=Welcome to Nexus
russian.FinishedBody=Warframe Nexus установлен.%n%nОткрывай приложение через меню «Пуск» или ярлык. Первое обновление данных выполнится автоматически.%n%nСохранённый каталог доступен даже без интернета.
english.FinishedBody=Warframe Nexus is installed.%n%nOpen the application from the Start menu or its shortcut. The first data refresh runs automatically.%n%nThe included catalog is available even offline.

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: checkedonce

[Files]
Source: "{#PayloadDir}\nexus-desktop.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\nexus-uninstall.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\nexus-installation.id"; DestDir: "{app}"; Flags: ignoreversion uninsneveruninstall
Source: "{#PayloadDir}\vcruntime140.dll"; DestDir: "{app}"
Source: "{#PayloadDir}\catalog.sqlite3"; DestDir: "{app}\data"; DestName: "nexus.sqlite3"; Flags: onlyifdoesntexist uninsneveruninstall
Source: "{#PayloadDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\README.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Warframe Nexus"; Filename: "{app}\nexus-desktop.exe"; WorkingDir: "{app}"; AppUserModelID: "Nexus.Warframe.Desktop"
Name: "{userdesktop}\Warframe Nexus"; Filename: "{app}\nexus-desktop.exe"; WorkingDir: "{app}"; Tasks: desktopicon; AppUserModelID: "Nexus.Warframe.Desktop"

[Run]
Filename: "{app}\nexus-desktop.exe"; Description: "{cm:LaunchNexus}"; Flags: nowait postinstall skipifsilent

[Code]
var
  LastNexusProgress: Integer;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Key, Launcher: String;
begin
  if CurStep = ssDone then begin
    Key := 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{39B4D931-4C96-4C13-AF87-68D1860E4977}_is1';
    Launcher := '"' + ExpandConstant('{app}\nexus-uninstall.exe') + '"';
    RegWriteStringValue(HKCU, Key, 'UninstallString', Launcher);
    RegWriteStringValue(HKCU, Key, 'QuietUninstallString', '"' + ExpandConstant('{uninstallexe}') + '" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART');
  end;
end;

function InitializeUninstall: Boolean;
var
  ExitCode: Integer;
begin
  Result := True;
  if (not UninstallSilent) and FileExists(ExpandConstant('{app}\nexus-uninstall.exe')) then begin
    if Exec(ExpandConstant('{app}\nexus-uninstall.exe'), '', '', SW_SHOWNORMAL, ewNoWait, ExitCode) then
      Result := False;
  end;
end;

procedure CurInstallProgressChanged(CurProgress, MaxProgress: Integer);
var
  ProgressFile: String;
  Percent: Integer;
begin
  if MaxProgress <= 0 then Exit;
  Percent := Round(CurProgress * 100.0 / MaxProgress);
  if Percent = LastNexusProgress then Exit;
  LastNexusProgress := Percent;
  ProgressFile := ExpandConstant('{param:NEXUSPROGRESS|}');
  if ProgressFile <> '' then
    SaveStringToFile(ProgressFile, IntToStr(CurProgress) + '/' + IntToStr(MaxProgress), False);
end;

procedure InitializeWizard;
begin
  LastNexusProgress := -1;
  WizardForm.WelcomeLabel1.Caption := CustomMessage('Welcome');
  WizardForm.WelcomeLabel1.Font.Size := 20;
  WizardForm.WelcomeLabel1.Font.Color := $0087c8e7;
  WizardForm.WelcomeLabel2.Caption := CustomMessage('WelcomeBody');
  WizardForm.PageNameLabel.Font.Color := $0087c8e7;
  WizardForm.PageDescriptionLabel.Font.Color := $00bcaea5;
  WizardForm.FinishedHeadingLabel.Caption := CustomMessage('Finished');
  WizardForm.FinishedHeadingLabel.Font.Color := $0087c8e7;
  WizardForm.FinishedLabel.Caption := CustomMessage('FinishedBody');
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo, MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
begin
  Result := MemoDirInfo + NewLine + NewLine + MemoTasksInfo + NewLine + NewLine + CustomMessage('ReadyNote');
end;
