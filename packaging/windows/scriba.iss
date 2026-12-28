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
; O Explorer percebe as associações na hora (W3).
ChangesAssociations=yes
Compression=lzma2
SolidCompression=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[CustomMessages]
en.AssocMd=Associate .md files with Scriba
en.OpenInScriba=Open in Scriba
en.MarkdownType=Markdown document
en.AppDescription=Markdown notes editor
ptbr.AssocMd=Associar arquivos .md ao Scriba
ptbr.OpenInScriba=Abrir no Scriba
ptbr.MarkdownType=Documento Markdown
ptbr.AppDescription=Editor de notas em Markdown

[Tasks]
; Marcada por padrão (P12). Só oferece "Abrir com"; o padrão é escolha do usuário (W5).
Name: "assoc"; Description: "{cm:AssocMd}"

[Files]
Source: "{#Source}\scriba.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Scriba"; Filename: "{app}\scriba.exe"; AppUserModelID: "app.scriba.Scriba"

[Registry]
; Esquema scriba:// (D9), só para este usuário. O desinstalador remove a chave.
Root: HKCU; Subkey: "Software\Classes\scriba"; ValueType: string; ValueData: "URL:Scriba"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\scriba"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\scriba\DefaultIcon"; ValueType: string; ValueData: "{app}\scriba.exe,0"
Root: HKCU; Subkey: "Software\Classes\scriba\shell\open\command"; ValueType: string; ValueData: """{app}\scriba.exe"" ""%1"""

; Arquivos .md (§8.4), tudo em HKCU e só com a tarefa assoc. Nunca o valor
; padrão de Classes\.md (W4): a extensão de outro programa não é tomada.
Root: HKCU; Subkey: "Software\Classes\Scriba.Markdown"; ValueType: string; ValueData: "{cm:MarkdownType}"; Tasks: assoc; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Scriba.Markdown\DefaultIcon"; ValueType: string; ValueData: """{app}\scriba.exe"",0"; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\Scriba.Markdown\shell\open\command"; ValueType: string; ValueData: """{app}\scriba.exe"" ""%1"""; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\.md\OpenWithProgids"; ValueType: string; ValueName: "Scriba.Markdown"; ValueData: ""; Tasks: assoc; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\Applications\scriba.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "Scriba"; Tasks: assoc; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Applications\scriba.exe\SupportedTypes"; ValueType: string; ValueName: ".md"; ValueData: ""; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\Applications\scriba.exe\shell\open\command"; ValueType: string; ValueData: """{app}\scriba.exe"" ""%1"""; Tasks: assoc
; "Abrir no Scriba" (W10): verbo secundário que não disputa a extensão.
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.md\shell\Scriba"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{cm:OpenInScriba}"; Tasks: assoc; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.md\shell\Scriba"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\scriba.exe"",0"; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.md\shell\Scriba\command"; ValueType: string; ValueData: """{app}\scriba.exe"" ""%1"""; Tasks: assoc
; Aplicativos padrão do Windows: Capabilities e RegisteredApplications.
; A chave-mãe some na desinstalação quando fica vazia.
Root: HKCU; Subkey: "Software\Scriba"; Tasks: assoc; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Scriba\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Scriba"; Tasks: assoc; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Scriba\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{cm:AppDescription}"; Tasks: assoc
Root: HKCU; Subkey: "Software\Scriba\Capabilities\FileAssociations"; ValueType: string; ValueName: ".md"; ValueData: "Scriba.Markdown"; Tasks: assoc
Root: HKCU; Subkey: "Software\Scriba\Capabilities\UrlAssociations"; ValueType: string; ValueName: "scriba"; ValueData: "scriba"; Tasks: assoc
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Scriba"; ValueData: "Software\Scriba\Capabilities"; Tasks: assoc; Flags: uninsdeletevalue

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

// O `scriba mcp`, que os agentes mantêm aberto, não tem janela para fechar e
// prende o executável. O Windows deixa renomear um programa em uso: o atual vira
// `.old`, como na atualização automática, e o aplicativo o apaga depois. A cópia
// no lugar dele garante que uma instalação interrompida não o perca.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Current, Previous: String;
begin
  Result := '';
  Current := ExpandConstant('{app}\scriba.exe');
  Previous := Current + '.old';
  DeleteFile(Previous);
  if RenameFile(Current, Previous) then
    CopyFile(Previous, Current, True);
end;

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
