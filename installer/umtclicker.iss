; Inno Setup 6/7. Derleme: scripts\package.ps1
#ifndef Version
  #error Surum /DVersion= ile verilir; scripts\package.ps1 kullanin.
#endif

[Setup]
AppId={{7C1E0B6A-4C2F-4E55-9C0B-2E6A5D3F9A41}
AppName=UMTClicker
AppVersion={#Version}
VersionInfoVersion={#Version}
DefaultDirName={autopf}\UMTClicker
DefaultGroupName=UMTClicker
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\LICENSE
SetupIconFile=..\crates\app\icon.ico
UninstallDisplayIcon={app}\UMTClicker.exe
OutputDir=..\dist
OutputBaseFilename=UMTClicker-{#Version}-setup
Compression=lzma2/ultra64
SolidCompression=yes
CloseApplications=yes

[Languages]
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
tr.OptGroup=Program ayarları (sonradan programdan da değiştirebilirsiniz):
tr.OptSound=Başlat/durdur sesi açık olsun
tr.OptSnow=Kar efekti açık olsun
tr.OptIndicator=Tıklarken ekran köşesinde simge gösterilsin
tr.CloseFirst=UMTClicker açık. Kaldırmadan önce tüm kopyaları kapatın.
en.CloseFirst=UMTClicker is running. Close every copy before uninstalling.
tr.OptUpdates=Yeni sürüm çıkınca haber ver (günde bir kez GitHub'a sorulur)
en.OptGroup=App settings (you can also change them later in the app):
en.OptSound=Play a sound on start/stop
en.OptSnow=Show the snow effect
en.OptIndicator=Show a corner icon while clicking
en.OptUpdates=Tell me about new versions (asks GitHub once a day)

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"
Name: "sound"; Description: "{cm:OptSound}"; GroupDescription: "{cm:OptGroup}"; Check: FirstInstall
Name: "snow"; Description: "{cm:OptSnow}"; GroupDescription: "{cm:OptGroup}"; Check: FirstInstall
Name: "indicator"; Description: "{cm:OptIndicator}"; GroupDescription: "{cm:OptGroup}"; Check: FirstInstall
Name: "updates"; Description: "{cm:OptUpdates}"; GroupDescription: "{cm:OptGroup}"; Check: FirstInstall

[Files]
Source: "..\target\release\umtclicker.exe"; DestDir: "{app}"; DestName: "UMTClicker.exe"; Flags: ignoreversion
Source: "installed.marker"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\UMTClicker"; Filename: "{app}\UMTClicker.exe"
Name: "{autodesktop}\UMTClicker"; Filename: "{app}\UMTClicker.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\UMTClicker.exe"; Description: "{cm:LaunchProgram,UMTClicker}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\defaults.ini"

[Code]
var
  Upgrading: Boolean;

// Güncellemede sorulmaz: programda yapılan ayarlar geri alınmasın.
function FirstInstall: Boolean;
begin
  Result := not Upgrading and not FileExists(ExpandConstant('{app}\UMTClicker.exe'));
end;

function InitializeUninstall: Boolean;
begin
  Result := True;
  // Sessiz kaldırmada sorulmaz; açık kopya varsa vazgeçilir.
  while Result and CheckForMutexes('UMTClicker.instance,UMTClicker.instance.2') do
    Result := SuppressibleMsgBox(CustomMessage('CloseFirst'), mbError, MB_OKCANCEL, IDCANCEL) = IDOK;
end;

function Flag(const Task: String): String;
begin
  if WizardIsTaskSelected(Task) then
    Result := 'true'
  else
    Result := 'false';
end;

function Choice(const Name: String): String;
begin
  Result := Name + '=' + Flag(Name);
end;

// Uygulama bu dosyayı kayıtlı ayardan yeniyse okur.
var
  WriteChoices: Boolean;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
  begin
    // Dosyalar kopyalanmadan önce karar ver.
    WriteChoices := FirstInstall;
    Upgrading := not WriteChoices;
  end;
  if (CurStep = ssPostInstall) and WriteChoices then
    if not SaveStringToFile(ExpandConstant('{app}\defaults.ini'),
      Choice('sound') + #13#10 + Choice('snow') + #13#10 + Choice('indicator') + #13#10 +
      'update_check=' + Flag('updates') + #13#10, False) then
      Log('defaults.ini yazilamadi');
end;
