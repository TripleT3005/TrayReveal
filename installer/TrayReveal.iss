; Version
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#define AppName "TrayReveal"
#define AppExe "TrayReveal.exe"
#ifndef AppUrl
  #error Pass the repository URL from Cargo.toml with /DAppUrl=...
#endif

; Setup
[Setup]
AppId={{442E1892-60E0-4D8F-BF5A-B9290C2F2B5F}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=TripleT3005
AppPublisherURL={#AppUrl}
AppSupportURL={#AppUrl}/issues
AppUpdatesURL={#AppUrl}/releases
AppCopyright=Copyright (c) TripleT3005
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
AllowNoIcons=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline dialog
UsedUserAreasWarning=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
SetupIconFile=..\assets\icons\icon.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
CloseApplications=yes
RestartApplications=no
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename={#AppName}-{#AppVersion}-windows-x64-setup

; Languages
[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "german"; MessagesFile: "compiler:Languages\German.isl"
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "dutch"; MessagesFile: "compiler:Languages\Dutch.isl"
Name: "polish"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "portuguese"; MessagesFile: "compiler:Languages\Portuguese.isl"
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "czech"; MessagesFile: "compiler:Languages\Czech.isl"
Name: "danish"; MessagesFile: "compiler:Languages\Danish.isl"
Name: "finnish"; MessagesFile: "compiler:Languages\Finnish.isl"
Name: "norwegian"; MessagesFile: "compiler:Languages\Norwegian.isl"
Name: "slovenian"; MessagesFile: "compiler:Languages\Slovenian.isl"
Name: "japanese"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "ukrainian"; MessagesFile: "compiler:Languages\Ukrainian.isl"
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "hebrew"; MessagesFile: "compiler:Languages\Hebrew.isl"

; Texts
[CustomMessages]
AutoStart=Start TrayReveal with Windows (for the current user)
german.AutoStart=TrayReveal mit Windows starten (für den aktuellen Benutzer)

; Tasks
[Tasks]
Name: "autostart"; Description: "{cm:AutoStart}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

; Files
[Files]
Source: "..\target\release\trayreveal.exe"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion
Source: "..\lang\*.lang"; DestDir: "{app}\lang"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

; Shortcuts
[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; Check: not WizardNoIcons
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

; Autostart
[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AppName}"; ValueData: """{app}\{#AppExe}"""; Tasks: autostart; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "{#AppName}"; Flags: uninsdeletevalue

; Start
[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

; Code
[Code]
// Constants
const
  StartupApprovedKey = 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run';
  ProcessTerminate = $0001;
  Synchronize = $00100000;
  WaitObject0 = 0;
  StopTimeoutMs = 5000;

// Types
#if VER < EncodeVer(7, 0, 0)
// Inno Setup 6, which the GitHub runners provide, has no HANDLE type and only builds 32-bit installers.
type
  HANDLE = LongWord;
#endif

// Windows API
function OpenProcess(DesiredAccess: DWORD; InheritHandle: BOOL; ProcessId: DWORD): HANDLE;
external 'OpenProcess@kernel32.dll stdcall';

function TerminateProcess(Process: HANDLE; ExitCode: UINT): BOOL;
external 'TerminateProcess@kernel32.dll stdcall';

function WaitForSingleObject(Handle: HANDLE; Milliseconds: DWORD): DWORD;
external 'WaitForSingleObject@kernel32.dll stdcall';

function CloseHandle(Handle: HANDLE): BOOL;
external 'CloseHandle@kernel32.dll stdcall';

// Running program
procedure StopProcess(ProcessId: DWORD);
var
  ProcessHandle: HANDLE;
begin
  ProcessHandle := OpenProcess(ProcessTerminate or Synchronize, False, ProcessId);
  if ProcessHandle = 0 then
  begin
    Log(Format('Cannot open process %d: %s', [ProcessId, SysErrorMessage(DLLGetLastError)]));
    Exit;
  end;
  try
    if not TerminateProcess(ProcessHandle, 1) then
      Log(Format('Cannot stop process %d: %s', [ProcessId, SysErrorMessage(DLLGetLastError)]))
    else if WaitForSingleObject(ProcessHandle, StopTimeoutMs) <> WaitObject0 then
      Log(Format('Process %d did not exit in time', [ProcessId]))
    else
      Log(Format('Stopped process %d', [ProcessId]));
  finally
    CloseHandle(ProcessHandle);
  end;
end;

// Stops only processes started from this installation, so that a portable copy keeps running,
// and waits until they have exited, because the files of a running program cannot be deleted.
procedure StopInstalledApp;
var
  AppPath, ProcessPath: String;
  Locator, Service, Processes, ProcessItem: Variant;
  Index: Integer;
begin
  AppPath := ExpandConstant('{app}\{#AppExe}');
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\CIMV2');
    Processes := Service.ExecQuery(
      'SELECT ProcessId, ExecutablePath FROM Win32_Process WHERE Name = ''{#AppExe}''');
    for Index := 0 to Processes.Count - 1 do
    begin
      ProcessItem := Processes.ItemIndex(Index);
      if not VarIsNull(ProcessItem.ExecutablePath) then
      begin
        ProcessPath := ProcessItem.ExecutablePath;
        if CompareText(ProcessPath, AppPath) = 0 then
          StopProcess(ProcessItem.ProcessId);
      end;
    end;
  except
    Log('Cannot look up running processes: ' + GetExceptionMessage);
  end;
end;

// Uninstall
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  case CurUninstallStep of
    usUninstall:
      StopInstalledApp;
    usPostUninstall:
      // Task Manager keeps a disabled autostart here; a [Registry] entry would create the key
      // that belongs to Windows if it does not exist yet.
      RegDeleteValue(HKEY_CURRENT_USER, StartupApprovedKey, '{#AppName}');
  end;
end;
