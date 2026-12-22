; MeariCut 설치 스크립트 (Inno Setup 6)
; 빌드: python build_exe.py  (자동 호출)  또는  ISCC /DAppVersion=1.0.0 installer\MeariCut.iss

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6E2B9C1A-4F7D-4B8E-9A35-2C1D8E7F0A51}
AppName=메아리컷
AppVersion={#AppVersion}
AppVerName=메아리컷 {#AppVersion}
AppPublisher=mOOnster
AppPublisherURL=https://github.com/mOOnster-Git/moonster-mearicut-releases
; 사용자 폴더에 설치 → 관리자 권한 없이 설치·업데이트
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\MeariCut
DefaultGroupName=메아리컷
DisableProgramGroupPage=yes
DisableDirPage=yes
OutputDir=..\dist\installer
OutputBaseFilename=MeariCut_Setup_{#AppVersion}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; 업데이트 시 실행 중인 프로그램 자동 종료
CloseApplications=force
UninstallDisplayIcon={app}\MeariCut.exe

[Languages]
Name: "korean"; MessagesFile: "compiler:Languages\Korean.isl"

[Tasks]
Name: "desktopicon"; Description: "바탕화면에 바로가기 만들기"; GroupDescription: "바로가기:"

[Files]
Source: "..\dist\MeariCut\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[InstallDelete]
; 이전 버전 잔여 파일 정리 (모델 폴더 제외)
Type: filesandordirs; Name: "{app}\_internal\*"

[Icons]
Name: "{group}\메아리컷"; Filename: "{app}\MeariCut.exe"
Name: "{group}\메아리컷 제거"; Filename: "{uninstallexe}"
Name: "{autodesktop}\메아리컷"; Filename: "{app}\MeariCut.exe"; Tasks: desktopicon

[Run]
; 설치 직후 실행 (자동 업데이트의 조용한 설치에서도 재실행되도록 skipifsilent 미사용)
Filename: "{app}\MeariCut.exe"; Description: "메아리컷 실행"; Flags: nowait postinstall
