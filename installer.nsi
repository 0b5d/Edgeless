Unicode true
!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
Name "Edgeless"
OutFile "Edgeless-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Edgeless"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "app\icons\icon.ico"
!define MUI_UNICON "app\icons\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Edgeless.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open Edgeless"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
VIProductVersion "1.10.0.0"
VIAddVersionKey "ProductName" "Edgeless"
VIAddVersionKey "FileDescription" "Edgeless Setup"
VIAddVersionKey "FileVersion" "1.10.0"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 0b5d. MIT License."
; Asks Edgeless to quit, which also works when it runs as administrator and this doesn't.
; 0x8003 is QUIT in sys/src/win.rs. What doesn't answer is closed the hard way.
!macro CloseEdgeless
  FindWindow $0 "EdgelessHidden"
  ${If} $0 <> 0
    SendMessage $0 0x8003 0 0 $1 /TIMEOUT=2000
    ${If} $1 = 1
    ${For} $2 1 50
      FindWindow $0 "EdgelessHidden"
      ${If} $0 = 0
        ${Break}
      ${EndIf}
      Sleep 100
    ${Next}
    ${EndIf}
  ${EndIf}
  nsExec::Exec '"$SYSDIR\taskkill.exe" /IM Edgeless.exe /F'
  Pop $0
  Sleep 400
!macroend
!define UN "Software\Microsoft\Windows\CurrentVersion\Uninstall\Edgeless"
Section
  !insertmacro CloseEdgeless
  SetOutPath "$INSTDIR"
  File /oname=Edgeless.exe "target\x86_64-pc-windows-gnu\release\edgeless.exe"
  File "target\x86_64-pc-windows-gnu\release\WebView2Loader.dll"
  File "LICENSES.txt"
  File "LICENSE"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Edgeless.lnk" "$INSTDIR\Edgeless.exe"
  WriteRegStr HKCU "${UN}" "DisplayName" "Edgeless"
  WriteRegStr HKCU "${UN}" "DisplayVersion" "1.10.0"
  WriteRegStr HKCU "${UN}" "DisplayIcon" "$INSTDIR\Edgeless.exe"
  WriteRegStr HKCU "${UN}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UN}" "NoModify" 1
  WriteRegDWORD HKCU "${UN}" "NoRepair" 1
SectionEnd
; An update from inside Edgeless installs silently and asks to be opened again.
Function .onInstSuccess
  ${IfNot} ${Silent}
    Return
  ${EndIf}
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/RELAUNCH" $1
  ${If} ${Errors}
    Return
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/HIDDEN" $1
  ${If} ${Errors}
    Exec '"$INSTDIR\Edgeless.exe" --updated'
  ${Else}
    Exec '"$INSTDIR\Edgeless.exe" --hidden'
  ${EndIf}
FunctionEnd
Section "Uninstall"
  !insertmacro CloseEdgeless
  Delete "$INSTDIR\Edgeless.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\LICENSES.txt"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Edgeless.lnk"
  DeleteRegKey HKCU "${UN}"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Edgeless"
SectionEnd
