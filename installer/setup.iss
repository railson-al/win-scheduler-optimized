; Instalador grafico (Inno Setup 6.4+). Gerado por installer\package.ps1, que passa a versao:
;   ISCC /DAppVersion=1.2.3 installer\setup.iss
;
; A instalacao do servico, a atualizacao e a migracao ficam todas em `win-scheduler-optimized.exe service setup`
; (o mesmo comando que o install.ps1 chama). Aqui ficam so o assistente, o atalho e a entrada em
; "Aplicativos instalados".

#ifndef AppVersion
  #error Informe a versao: ISCC /DAppVersion=1.2.3 setup.iss
#endif
#ifndef OutDir
  #define OutDir "..\dist"
#endif
#define AppName "WinSchedulerOptimized"
#define Exe "win-scheduler-optimized.exe"
#define GuiExe "win-scheduler-optimized-gui.exe"
#define Url "https://github.com/railson-al/win-scheduler-optimized"

[Setup]
; Nunca mude o AppId: e por ele que o Windows reconhece uma atualizacao.
AppId={{7C0E5B0A-3D0B-4C1E-9B52-5A0F6E1D8C47}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
VersionInfoVersion={#AppVersion}
AppPublisher=Railson Almeida
AppPublisherURL={#Url}
AppSupportURL={#Url}/issues
AppUpdatesURL={#Url}/releases
; Pasta fixa: e a mesma em que `service setup` instala os executaveis.
DefaultDirName={commonpf64}\{#AppName}
DisableDirPage=yes
UsePreviousAppDir=no
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
LicenseFile=..\LICENSE
OutputDir={#OutDir}
OutputBaseFilename={#AppName}-{#AppVersion}-x64-setup
UninstallDisplayIcon={app}\{#GuiExe}
; A GUI aberta e detectada por `service setup`, antes de qualquer alteracao.
CloseApplications=no
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Dirs]
; `service setup` cria a pasta antes do Inno, que por isso nao a removeria sozinho (so a remove se estiver vazia).
Name: "{app}"; Flags: uninsalwaysuninstall

[Files]
; Extraidos para a pasta temporaria; quem os copia para {app} e `service setup`.
Source: "..\target\release\{#Exe}"; Flags: dontcopy
Source: "..\target\release\{#GuiExe}"; Flags: dontcopy
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{commonprograms}\{#AppName}"; Filename: "{app}\{#GuiExe}"; WorkingDir: "{app}"

[Run]
Filename: "{app}\{#GuiExe}"; Description: "Abrir o {#AppName}"; Flags: postinstall shellexec nowait skipifsilent

[UninstallRun]
Filename: "{app}\{#Exe}"; Parameters: "service uninstall"; Flags: runhidden; RunOnceId: "RemoverServico"

[UninstallDelete]
Type: files; Name: "{app}\{#Exe}"
Type: files; Name: "{app}\{#GuiExe}"

[Code]
// Um texto no resultado interrompe a instalacao, mostra o motivo e faz o setup terminar com codigo diferente de 0.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Output: TExecOutput;
  Code, I: Integer;
  Params, DataDir: String;
begin
  Result := '';
  Params := 'service setup';
  // Opcional: setup.exe /DATADIR="D:\dados". Sem ele, uma instalacao existente mantem a pasta que ja usa.
  DataDir := ExpandConstant('{param:DATADIR|}');
  if DataDir <> '' then
    Params := Params + ' --data-dir "' + RemoveBackslashUnlessRoot(DataDir) + '"';
  try
    ExtractTemporaryFile('{#Exe}');
    ExtractTemporaryFile('{#GuiExe}');
    if not ExecAndCaptureOutput(ExpandConstant('{tmp}\{#Exe}'), Params, '', SW_HIDE, ewWaitUntilTerminated, Code, Output) then
      Result := SysErrorMessage(Code)
    else begin
      for I := 0 to GetArrayLength(Output.StdOut) - 1 do
        Log(Output.StdOut[I]);
      for I := 0 to GetArrayLength(Output.StdErr) - 1 do
        Log(Output.StdErr[I]);
      if Code <> 0 then begin
        Result := 'N' + #$00E3 + 'o foi poss' + #$00ED + 'vel instalar o servi' + #$00E7 + 'o.' + #13#10;
        for I := 0 to GetArrayLength(Output.StdErr) - 1 do
          Result := Result + #13#10 + Output.StdErr[I];
      end;
    end;
  except
    Result := GetExceptionMessage;
  end;
end;
