[Setup]
AppId={{6C0E4A55-2B3D-4B7A-9D2F-5A8E1C7B9F10}
AppName=Vizamba
AppVersion={#AppVersion}
DefaultDirName={autopf}\Vizamba
DefaultGroupName=Vizamba
; Installed over SoundEra (the same AppId): the folder stays, the Start menu group takes the new name.
UsePreviousGroup=no
PrivilegesRequired=lowest
OutputDir={#OutDir}
OutputBaseFilename=Vizamba-{#AppVersion}-Setup
SetupIconFile=vizamba.ico
UninstallDisplayIcon={app}\Vizamba.exe
Compression=lzma2
SolidCompression=yes
; A program updating itself starts this installer and quits. Caught still closing, "yes" would give up without a word.
CloseApplications=force
RestartApplications=yes
WizardStyle=modern

[InstallDelete]
; What the program left under its old name, SoundEra.
Type: files; Name: "{app}\SoundEra.exe"
Type: filesandordirs; Name: "{autoprograms}\SoundEra"
Type: files; Name: "{autodesktop}\SoundEra.lnk"

[Files]
Source: "{#Binary}"; DestDir: "{app}"; DestName: "Vizamba.exe"; Flags: ignoreversion

[Icons]
Name: "{group}\Vizamba"; Filename: "{app}\Vizamba.exe"
Name: "{autodesktop}\Vizamba"; Filename: "{app}\Vizamba.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "A shortcut on the desktop"; Flags: unchecked

[Run]
Filename: "{app}\Vizamba.exe"; Description: "Start Vizamba"; Flags: nowait postinstall skipifsilent
Filename: "{app}\Vizamba.exe"; Flags: nowait; Check: WizardSilent
