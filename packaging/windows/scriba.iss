; Instalador por usuário (D25): sem administrador, em
; %LocalAppData%\Programs\Scriba. Compilado por package.ps1:
;
;   ISCC /DVersion=1.2.3 /DSource=<pasta com scriba.exe> /DOutput=<pasta> scriba.iss

#ifndef Version
  #error Falta /DVersion
#endif
#ifndef Source
  #error Falta /DSource
#endif
#ifndef Output
  #error Falta /DOutput
#endif

[Setup]
; Identifica a instalação entre versões: não mudar.
AppId={{6F1E7C1B-8C3A-4E57-9D5B-2B4A1E0D9C73}
AppName=Scriba
AppVersion={#Version}
AppVerName=Scriba {#Version}
AppPublisher=Scriba
AppPublisherURL=https://github.com/LuizFer1/scriba
DefaultDirName={localappdata}\Programs\Scriba
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; O aplicativo cria este mutex enquanto roda: instalar ou remover pede para
; fechá-lo, sem matar nada com texto por salvar.
AppMutex=ScribaRunning
OutputDir={#Output}
OutputBaseFilename=scriba-{#Version}-windows-x64-setup
SetupIconFile=..\icon\scriba.ico
UninstallDisplayIcon={app}\scriba.exe
UninstallDisplayName=Scriba
WizardStyle=modern
Compression=lzma2
SolidCompression=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Files]
Source: "{#Source}\scriba.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Scriba"; Filename: "{app}\scriba.exe"; AppUserModelID: "app.scriba.Scriba"

[Registry]
; Esquema scriba:// (D9), só para este usuário. O desinstalador remove a chave.
Root: HKCU; Subkey: "Software\Classes\scriba"; ValueType: string; ValueData: "URL:Scriba"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\scriba"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\scriba\DefaultIcon"; ValueType: string; ValueData: "{app}\scriba.exe,0"
Root: HKCU; Subkey: "Software\Classes\scriba\shell\open\command"; ValueType: string; ValueData: """{app}\scriba.exe"" ""%1"""

[Run]
Filename: "{app}\scriba.exe"; Description: "{cm:LaunchProgram,Scriba}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; O que a atualização automática cria. As configurações e as notas ficam.
Type: files; Name: "{app}\scriba.exe.old"
Type: files; Name: "{app}\scriba.exe.new"
Type: files; Name: "{app}\scriba.exe.failed"
Type: dirifempty; Name: "{app}"
; Só o que se refaz mora aqui. A pasta inteira: uma versão atualizada sozinha
; continua com este desinstalador, que não conheceria uma subpasta nova.
Type: filesandordirs; Name: "{localappdata}\Scriba"

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  ApprovedKey = 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run';

// "Iniciar com o sistema" é gravado pelo aplicativo. Só sai o que aponta para
// esta instalação: uma cópia portátil continua como estava.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Command: String;
begin
  if CurUninstallStep <> usUninstall then
    exit;
  if not RegQueryStringValue(HKCU, RunKey, 'Scriba', Command) then
    exit;
  if Pos(Lowercase(ExpandConstant('{app}\scriba.exe')), Lowercase(Command)) = 0 then
    exit;
  RegDeleteValue(HKCU, RunKey, 'Scriba');
  RegDeleteValue(HKCU, ApprovedKey, 'Scriba');
end;
