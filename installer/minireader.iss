; Установщик MiniReader (Inno Setup 6). Собирается скриптом build-installer.ps1.
; Установка на пользователя (без прав администратора) — так работает и автообновление программы.
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6B1F3E52-4B0A-4C77-9D52-3A1C6A7E0D11}
AppName=MiniReader
AppVersion={#AppVersion}
AppPublisher=MiniReader
AppPublisherURL=https://github.com/vadimmorion-commits/MiniReader
DefaultDirName={autopf}\MiniReader
DefaultGroupName=MiniReader
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\minireader.exe
SetupIconFile=..\icon\minireader-icon.ico
OutputDir=..\dist
; Имя не должно начинаться с «minireader»: автообновление ищет в релизе именно minireader*.exe.
OutputBaseFilename=Setup-MiniReader-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes
RestartApplications=no
LicenseFile=..\LICENSE

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\release\minireader.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PdfiumDll}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion
#ifdef DjvuDll
Source: "{#DjvuDll}"; DestDir: "{app}"; Flags: ignoreversion
#endif

[Icons]
Name: "{autoprograms}\MiniReader"; Filename: "{app}\minireader.exe"
Name: "{autodesktop}\MiniReader"; Filename: "{app}\minireader.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\minireader.exe"; Description: "{cm:LaunchProgram,MiniReader}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Книги и настройки в %APPDATA%\MiniReader при удалении программы не трогаем.
Type: files; Name: "{app}\*.old.exe"
