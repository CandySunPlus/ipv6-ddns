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
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion
[Icons]
Name: "{autoprograms}\IPv6 DDNS"; Filename: "{app}\IPv6-DDNS.exe"
