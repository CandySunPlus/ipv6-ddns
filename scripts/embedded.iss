[Setup]
AppId=com.ipv6ddns.app
AppName=IPv6 DDNS
AppVersion=0.1.0-r3
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DefaultDirName={autopf}\IPv6 DDNS
UsePreviousAppDir=no
DisableDirPage=yes
PrivilegesRequired=admin
OutputDir=..\dist
OutputBaseFilename=IPv6-DDNS-r3-x64
UninstallDisplayIcon={app}\IPv6-DDNS.exe
[Files]
Source: "..\target\release\ipv6-ddns.exe"; DestDir: "{app}"; DestName: "IPv6-DDNS.exe"; Flags: ignoreversion
Source: "{#Native}\TailRemote.exe"; DestDir: "{app}\Helpers"; Flags: ignoreversion
Source: "{#Native}\Web\*"; DestDir: "{app}\Helpers\Web"; Flags: recursesubdirs ignoreversion
Source: "{#Native}\LICENSE"; DestDir: "{app}\Helpers"
Source: "{#Native}\THIRD_PARTY_LICENSES.md"; DestDir: "{app}\Helpers"
Source: "{#Gateway}\*"; DestDir: "{app}\Helpers\DDNSGateway"; Flags: recursesubdirs ignoreversion
[Icons]
Name: "{autoprograms}\IPv6 DDNS"; Filename: "{app}\IPv6-DDNS.exe"
