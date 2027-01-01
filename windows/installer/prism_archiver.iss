; PRISM Archiver — Windows x64 Inno Setup 6 Installer Script
; Compiled via: ISCC.exe /DAppVersion=1.0.0 /DOutputBaseFilename=PRISM-Archiver-1.0.0-windows-x64-setup windows\installer\prism_archiver.iss

#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif

#ifndef OutputBaseFilename
  #define OutputBaseFilename "PRISM-Archiver-Setup"
#endif

#define AppName "PRISM Archiver"
#define AppPublisher "MinaryHub"
#define AppURL "https://github.com/MinaryHub/prism-archiver"
#define AppExeName "prism_archiver.exe"

[Setup]
AppId={{C94A2F7E-8B31-4C62-A915-7D2E5E84F301}}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} v{#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}/issues
AppUpdatesURL={#AppURL}/releases
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
SetupIconFile=..\runner\resources\app_icon.ico
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName} v{#AppVersion}
OutputDir=..\..\build\windows\installer
OutputBaseFilename={#OutputBaseFilename}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
ChangesAssociations=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "korean"; MessagesFile: "compiler:Languages\Korean.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "associateprism"; Description: "Associate .prism and .prsm archive files with {#AppName}"; GroupDescription: "File Associations"

[Files]
Source: "..\..\build\windows\x64\runner\Release\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\{#AppExeName}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Registry]
Root: HKA; Subkey: "Software\Classes\.prism"; ValueType: string; ValueName: ""; ValueData: "PrismArchiverFile"; Flags: uninsdeletevalue; Tasks: associateprism
Root: HKA; Subkey: "Software\Classes\.prsm"; ValueType: string; ValueName: ""; ValueData: "PrismStreamFile"; Flags: uninsdeletevalue; Tasks: associateprism

Root: HKA; Subkey: "Software\Classes\PrismArchiverFile"; ValueType: string; ValueName: ""; ValueData: "PRISM Compressed Archive (.prism)"; Flags: uninsdeletekey; Tasks: associateprism
Root: HKA; Subkey: "Software\Classes\PrismArchiverFile\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"; Tasks: associateprism
Root: HKA; Subkey: "Software\Classes\PrismArchiverFile\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" ""%1"""; Tasks: associateprism

Root: HKA; Subkey: "Software\Classes\PrismStreamFile"; ValueType: string; ValueName: ""; ValueData: "PRISM Lossless Stream (.prsm)"; Flags: uninsdeletekey; Tasks: associateprism
Root: HKA; Subkey: "Software\Classes\PrismStreamFile\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"; Tasks: associateprism
Root: HKA; Subkey: "Software\Classes\PrismStreamFile\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" ""%1"""; Tasks: associateprism

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(AppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
