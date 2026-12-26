; Installateur Windows. Appelé par build.sh :
;   ISCC /DVersion=X.Y.Z /DArch=x64|x86|arm64 /DExe=chemin rmoney.iss
#define Data "{localappdata}\RMoney"

[Setup]
AppId={{6E0B7C52-3D0B-4E0C-9A57-5B1C2F6D8A41}
AppName=RMoney
AppVersion={#Version}
AppVerName=RMoney {#Version}
AppPublisher=WinstoneDev
AppPublisherURL=https://github.com/WinstoneDev/RMoney
AppSupportURL=https://github.com/WinstoneDev/RMoney/issues
AppUpdatesURL=https://github.com/WinstoneDev/RMoney/releases
VersionInfoVersion={#Version}
VersionInfoDescription=Installation de RMoney
MinVersion=10.0.17763
#if Arch == "x64"
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#elif Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#elif Arch == "x86"
ArchitecturesAllowed=x86compatible
#else
#error Architecture inconnue
#endif
; Installation pour l'utilisateur courant : aucun droit d'administrateur.
PrivilegesRequired=lowest
DefaultDirName={autopf}\RMoney
DisableProgramGroupPage=yes
DisableWelcomePage=no
DisableDirPage=no
LicenseFile=..\..\LICENSE
OutputDir=..\..\dist
OutputBaseFilename=RMoney-{#Version}-windows-{#Arch}-setup
Compression=lzma2/ultra64
SolidCompression=yes
SetupIconFile=icon.ico
UninstallDisplayIcon={app}\RMoney.exe
UninstallDisplayName=RMoney
WizardStyle=modern dynamic
WizardImageFile=side-164.png,side-328.png
WizardSmallImageFile=small-58.png,small-116.png
WizardImageFileDynamicDark=side-164.png,side-328.png
WizardSmallImageFileDynamicDark=small-58.png,small-116.png

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[Messages]
WelcomeLabel1=Bienvenue dans RMoney
WelcomeLabel2=Cet assistant installe RMoney {#Version}, votre budget personnel local et privé.%n%nAucun compte, aucun serveur : vos données restent sur cet ordinateur.%n%nSi RMoney est ouvert, fermez-le avant de continuer.
FinishedHeadingLabel=RMoney est prêt
FinishedLabelNoIcons=RMoney est installé sur cet ordinateur.
FinishedLabel=RMoney est installé. Vous le retrouverez dans le menu Démarrer.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "RMoney.exe"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\RMoney"; Filename: "{app}\RMoney.exe"
Name: "{autodesktop}\RMoney"; Filename: "{app}\RMoney.exe"; Tasks: desktopicon; Check: WantsDesktopIcon

[Run]
Filename: "{app}\RMoney.exe"; Description: "{cm:LaunchProgram,RMoney}"; Flags: nowait postinstall skipifsilent

[Code]
const
  Client = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

var
  Relaunch: String;

{ Mise à jour lancée par RMoney : aucune question, et ce que la personne a
  retiré, comme le raccourci du bureau, ne revient pas. }
function Updating: Boolean;
begin
  Result := ExpandConstant('{param:MAJ|0}') = '1';
end;

function WantsDesktopIcon: Boolean;
begin
  Result := not Updating or FileExists(ExpandConstant('{autodesktop}\RMoney.lnk'));
end;

function InUse(const Name: String): Boolean;
var
  F: TFileStream;
begin
  Result := False;
  if FileExists(Name) then
    try
      F := TFileStream.Create(Name, fmOpenReadWrite or fmShareExclusive);
      F.Free;
    except
      Result := True;
    end;
end;

{ RMoney lance l'installateur juste avant de se fermer : attendre sa fin. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  I: Integer;
  Exe: String;
begin
  Result := '';
  if not Updating then
    exit;
  Exe := ExpandConstant('{app}\RMoney.exe');
  if ExpandConstant('{param:RELANCE|0}') = '1' then
    Relaunch := Exe;
  I := 0;
  while InUse(Exe) and (I < 100) do
  begin
    Sleep(200);
    I := I + 1;
  end;
  if InUse(Exe) then
    Result := 'RMoney est encore ouvert.';
end;

{ Réussite ou échec, rouvrir l'application si elle s'est fermée pour cela. }
procedure DeinitializeSetup;
var
  Code: Integer;
begin
  if Relaunch <> '' then
    Exec(Relaunch, '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

function HasWebView2: Boolean;
var
  V: String;
begin
  Result := (RegQueryStringValue(HKLM32, 'SOFTWARE\' + Client, 'pv', V) and (V <> '') and (V <> '0.0.0.0'))
    or (RegQueryStringValue(HKCU, 'Software\' + Client, 'pv', V) and (V <> '') and (V <> '0.0.0.0'));
end;

procedure CurStepChanged(Step: TSetupStep);
var
  Code: Integer;
begin
  if (Step = ssPostInstall) and not HasWebView2 then
    if SuppressibleMsgBox('RMoney a besoin de Microsoft Edge WebView2, absent de cet ordinateur.' + #13#10#13#10
      + 'Ouvrir la page de téléchargement de Microsoft ?', mbConfirmation, MB_YESNO, IDNO) = IDYES then
      ShellExec('open', 'https://developer.microsoft.com/microsoft-edge/webview2/', '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if (Step = usPostUninstall) and DirExists(ExpandConstant('{#Data}')) then
    SuppressibleMsgBox('Vos données sont conservées dans :' + #13#10 + ExpandConstant('{#Data}')
      + #13#10#13#10 + 'Supprimez ce dossier si vous n''en avez plus besoin.', mbInformation, MB_OK, IDOK);
end;
