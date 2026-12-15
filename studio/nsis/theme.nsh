; Aletheia installer theme: follows the Windows light/dark setting and shows
; looping dots while files are copied. SetCtlColors reads literal colours at
; compile time, so each palette has its own branch.
!include LogicLib.nsh
!include WinMessages.nsh
!include nsDialogs.nsh

Var ThemeDark
Var DotsPhase
Var DotsOn

Function ThemeDetect
  StrCpy $ThemeDark 0
  ClearErrors
  ReadRegDWORD $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Themes\Personalize" "AppsUseLightTheme"
  ${IfNot} ${Errors}
  ${AndIf} $0 = 0
    StrCpy $ThemeDark 1
  ${EndIf}
FunctionEnd

!macro ThemePaint BG FG MUTED
  SetCtlColors $HWNDPARENT "" ${BG}
  GetDlgItem $0 $HWNDPARENT 1034
  SetCtlColors $0 "" ${BG}
  GetDlgItem $0 $HWNDPARENT 1037
  SetCtlColors $0 ${FG} ${BG}
  GetDlgItem $0 $HWNDPARENT 1038
  SetCtlColors $0 ${MUTED} ${BG}
  GetDlgItem $0 $HWNDPARENT 1256
  SetCtlColors $0 "" ${BG}
  FindWindow $1 "#32770" "" $HWNDPARENT
  SetCtlColors $1 "" ${BG}
  StrCpy $2 1000
  Loop${BG}:
    GetDlgItem $3 $1 $2
    ${If} $3 <> 0
    ${AndIf} $2 <> 1004
      SetCtlColors $3 ${FG} ${BG}
    ${EndIf}
    IntOp $2 $2 + 1
    ${If} $2 < 1300
      Goto Loop${BG}
    ${EndIf}
!macroend

Function ThemeShow
  
  Call ThemeDetect
  ${If} $ThemeDark = 1
    !insertmacro ThemePaint 1E1E22 E8E8EA 9A9AA2
  ${Else}
    !insertmacro ThemePaint F4F4F6 1A1A1C 62626A
  ${EndIf}
FunctionEnd

Function ThemeShowInst
  Call ThemeShow
  GetDlgItem $0 $HWNDPARENT 1038
  ${If} $ThemeDark = 1
    SetCtlColors $0 FFFFFF 1E1E22
  ${Else}
    SetCtlColors $0 000000 F4F4F6
  ${EndIf}
FunctionEnd
