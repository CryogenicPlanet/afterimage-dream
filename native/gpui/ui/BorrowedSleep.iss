; Inno Setup 6 installer script for Borrowed Sleep (Windows x64).
;
; Invoked automatically by `native\gpui\build.ps1 -Installer`, or directly via:
;   ISCC.exe native\gpui\ui\BorrowedSleep.iss
;
; Optional preprocessor overrides:
;   /DAppVersion=0.1.0
;   /DSourceDir=C:\path\to\dist-win64\Borrowed Sleep
;   /DOutputDir=C:\path\to\output
;   /DOutputBaseFilename=Borrowed-Sleep-Setup-x64

#ifndef AppName
  #define AppName "Borrowed Sleep"
#endif
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef AppPublisher
  #define AppPublisher "Borrowed Sleep"
#endif
#ifndef AppExeName
  #define AppExeName "after-the-vows.exe"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist-win64\Borrowed Sleep"
#endif
#ifndef OutputDir
  #define OutputDir ".."
#endif
#ifndef OutputBaseFilename
  #define OutputBaseFilename "Borrowed-Sleep-Setup-x64"
#endif

[Setup]
; Double opening brace escapes `{` so the literal GUID is registered as AppId.
AppId={{7B6F1B4A-4C7D-4A89-9E71-0F3C8A4B9D2E}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseFilename}
SetupIconFile=moongate.ico
UninstallDisplayIcon={app}\Resources\moongate.ico
UninstallDisplayName={#AppName}
Compression=lzma2/normal
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\bin\after-the-vows.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "{#SourceDir}\bin\*.dll"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "{#SourceDir}\Resources\*"; DestDir: "{app}\Resources"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#SourceDir}\Borrowed Sleep.bat"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\bin\{#AppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\Resources\moongate.ico"; Comment: "Launch {#AppName}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\bin\{#AppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\Resources\moongate.ico"; Comment: "Launch {#AppName}"; Tasks: desktopicon

[Run]
Filename: "{app}\bin\{#AppExeName}"; WorkingDir: "{app}"; Description: "{cm:LaunchProgram,{#StringChange(AppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
