; The Windows installer, made with Inno Setup: iscc /DVersion=0.0.1 installer.iss
; It installs for one user, so it asks for no administrator.
[Setup]
AppId=io.github.gtechgovind.codez
AppName=Codez
AppVersion={#Version}
AppPublisher=Govind Yadav
AppPublisherURL=https://github.com/GtechGovind/codez
LicenseFile=..\..\LICENSE
PrivilegesRequired=lowest
DefaultDirName={autopf}\Codez
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\assets\icons\Codez.ico
UninstallDisplayIcon={app}\Codez.exe
OutputDir=..\..\dist
OutputBaseFilename=Codez-{#Version}-windows-x86_64-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Files]
Source: "..\..\target\release\codez.exe"; DestDir: "{app}"; DestName: "Codez.exe"; Flags: ignoreversion

[Tasks]
Name: desktopicon; Description: "Create a desktop icon"; Flags: unchecked

[Icons]
Name: "{autoprograms}\Codez"; Filename: "{app}\Codez.exe"
Name: "{autodesktop}\Codez"; Filename: "{app}\Codez.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Codez.exe"; Description: "Start Codez"; Flags: nowait postinstall skipifsilent
