Unicode true
Name "Rplayer"
OutFile "..\..\target\packages\Rplayer-v${VERSION}-windows-x86_64-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Rplayer"
InstallDirRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rplayer" "InstallLocation"
RequestExecutionLevel user
Icon "rplayer.ico"
UninstallIcon "rplayer.ico"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rplayer"

Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section
  SetOutPath "$INSTDIR"
  File /r "..\..\target\package-windows\Rplayer\*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Rplayer.lnk" "$INSTDIR\bin\Rplayer.exe" "" "$INSTDIR\rplayer.ico"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Rplayer"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\rplayer.ico"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\Rplayer.lnk"
  Delete "$INSTDIR\bin\Rplayer.exe"
  Delete "$INSTDIR\Resources\low.wav"
  Delete "$INSTDIR\Resources\low.png"
  Delete "$INSTDIR\Resources\low.json"
  Delete "$INSTDIR\Resources\high.wav"
  Delete "$INSTDIR\Resources\high.png"
  Delete "$INSTDIR\Resources\high.json"
  Delete "$INSTDIR\rplayer.ico"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR\bin"
  RMDir "$INSTDIR\Resources"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
