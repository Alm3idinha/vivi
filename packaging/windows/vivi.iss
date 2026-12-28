; Inno Setup script for the per-user Windows installer
; (vivi-X.Y.Z-windows-x64-setup.exe / vivi-X.Y.Z-windows-arm64-setup.exe). Built by packaging/windows/build-installer.ps1,
; which stages vivi.exe, libmpv-2.dll, the app-local VC++ runtime DLLs and this folder's
; vivi.ico into StageDir, then runs ISCC with the defines below.
;
; Installs to %LOCALAPPDATA%\Programs\Vivi without admin rights, adds a Start menu
; shortcut (and optionally a desktop one) and registers the uninstaller in Settings > Apps.
; It also lists Vivi in "Open with" and in Settings > Apps > Default apps for the media files Vivi
; plays (Applications\vivi.exe, the Vivi.Media ProgID, OpenWithProgids, Capabilities). It never
; changes the user's default player: Windows lets only the user pick one.
; Settings, the library and caches (%USERPROFILE%\.config\vivi etc.) are left on uninstall.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef NameVersion
  #define NameVersion "dev"
#endif
#ifndef Arch
  #define Arch "x64"
#endif
#ifndef StageDir
  #define StageDir "stage"
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif

[Setup]
; Fixed for every version: the same AppId makes a new installer upgrade the old install.
AppId={{B9287A0D-104B-47DD-A6DA-D9551641F5A7}
AppName=Vivi
AppVersion={#AppVersion}
AppVerName=Vivi {#NameVersion}
AppPublisher=Popelyshyn Ruslan
AppPublisherURL=https://viviplayer.app
AppSupportURL=https://github.com/Loafer19/vivi/issues
AppUpdatesURL=https://github.com/Loafer19/vivi/releases
AppCopyright=MIT License
VersionInfoVersion={#AppVersion}
VersionInfoProductName=Vivi
VersionInfoDescription=Vivi Setup
; Per-user by default ({autopf} = %LOCALAPPDATA%\Programs); /ALLUSERS on the command line
; installs for everyone (Program Files, needs admin).
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline
DefaultDirName={autopf}\Vivi
DefaultGroupName=Vivi
DisableProgramGroupPage=yes
DisableDirPage=auto
#if Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
; x64compatible: also Windows 11 on Arm (x64 emulation), though the arm64 installer is native there.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
MinVersion=10.0
OutputDir={#OutputDir}
OutputBaseFilename=vivi-{#NameVersion}-windows-{#Arch}-setup
SetupIconFile=vivi.ico
UninstallDisplayIcon={app}\vivi.exe
UninstallDisplayName=Vivi
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; Close a running Vivi (Restart Manager) before files are replaced or removed.
CloseApplications=yes
RestartApplications=no
; Tell Explorer that file associations changed, so "Open with" and icons refresh without a reboot.
ChangesAssociations=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#StageDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Vivi"; Filename: "{app}\vivi.exe"; IconFilename: "{app}\vivi.ico"; Comment: "Media player"
Name: "{autodesktop}\Vivi"; Filename: "{app}\vivi.exe"; IconFilename: "{app}\vivi.ico"; Comment: "Media player"; Tasks: desktopicon

[Registry]
; "vivi" in Win+R and Start > Run finds the installed exe.
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\vivi.exe"; ValueType: string; ValueName: ""; ValueData: "{app}\vivi.exe"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\vivi.exe"; ValueType: string; ValueName: "Path"; ValueData: "{app}"

; "Open with": Windows lists apps registered under Applications\<exe>, named by FriendlyAppName.
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "Vivi"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\vivi.exe,0"
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\vivi.exe"" ""%1"""
; video
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".mp4"; ValueData: ""; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".mkv"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".webm"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".avi"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".mov"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".m4v"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".wmv"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".flv"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".ts"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".m2ts"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".mpg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".mpeg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".ogv"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".3gp"; ValueData: ""
; audio
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".mp3"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".flac"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".ogg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".opus"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".m4a"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".aac"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".wav"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".wma"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".alac"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".aiff"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".ape"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".mka"; ValueData: ""
; playlists
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".m3u"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".m3u8"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".pls"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".xspf"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\vivi.exe\SupportedTypes"; ValueType: string; ValueName: ".cue"; ValueData: ""

; ProgID for Vivi's media files, referenced by OpenWithProgids and Capabilities below.
Root: HKA; Subkey: "Software\Classes\Vivi.Media"; ValueType: string; ValueName: ""; ValueData: "Vivi Media File"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Vivi.Media"; ValueType: string; ValueName: "FriendlyTypeName"; ValueData: "Vivi Media File"
Root: HKA; Subkey: "Software\Classes\Vivi.Media\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\vivi.exe,0"
Root: HKA; Subkey: "Software\Classes\Vivi.Media\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\vivi.exe"" ""%1"""

; Adds Vivi to each extension's "Open with" list. Only this value is removed on uninstall, so other
; players' entries and the extension keys themselves stay untouched.
; video
Root: HKA; Subkey: "Software\Classes\.mp4\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mkv\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.webm\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.avi\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mov\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.m4v\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.wmv\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.flv\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ts\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.m2ts\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mpg\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mpeg\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ogv\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.3gp\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
; audio
Root: HKA; Subkey: "Software\Classes\.mp3\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.flac\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ogg\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.opus\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.m4a\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.aac\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.wav\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.wma\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.alac\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.aiff\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ape\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mka\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
; playlists
Root: HKA; Subkey: "Software\Classes\.m3u\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.m3u8\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pls\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.xspf\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.cue\OpenWithProgids"; ValueType: string; ValueName: "Vivi.Media"; ValueData: ""; Flags: uninsdeletevalue

; Settings > Apps > Default apps lists apps registered in RegisteredApplications.
Root: HKA; Subkey: "Software\Vivi"; ValueType: none; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Vivi\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Vivi"
Root: HKA; Subkey: "Software\Vivi\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Fast, lightweight media player powered by mpv"
; video
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mp4"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mkv"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webm"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".avi"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mov"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4v"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wmv"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".flv"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ts"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m2ts"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpg"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpeg"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ogv"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".3gp"; ValueData: "Vivi.Media"
; audio
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mp3"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".flac"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ogg"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".opus"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4a"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aac"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wav"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wma"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".alac"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aiff"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ape"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mka"; ValueData: "Vivi.Media"
; playlists
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m3u"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m3u8"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pls"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".xspf"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\Vivi\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cue"; ValueData: "Vivi.Media"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Vivi"; ValueData: "Software\Vivi\Capabilities"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\vivi.exe"; Description: "{cm:LaunchProgram,Vivi}"; Flags: nowait postinstall skipifsilent
