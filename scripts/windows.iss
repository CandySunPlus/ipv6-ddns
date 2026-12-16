[Setup]
AppId=com.ipv6ddns.app
AppName=IPv6 DDNS
AppVersion=0.1.0-2026121609
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DefaultDirName={autopf}\IPv6 DDNS
UsePreviousAppDir=yes
DisableDirPage=yes
PrivilegesRequired=admin
CloseApplications=no
OutputDir=..\dist
OutputBaseFilename=IPv6-DDNS-2026121609-x64
UninstallDisplayIcon={app}\IPv6-DDNS.exe

[Files]
Source: "{#Binary}"; DestDir: "{app}"; DestName: "IPv6-DDNS.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\IPv6 DDNS"; Filename: "{app}\IPv6-DDNS.exe"
