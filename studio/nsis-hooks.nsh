!include "${__FILEDIR__}\nsis\theme.nsh"

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    ; Downloaded after install, so not in the uninstaller's file list.
    Delete "$INSTDIR\speech\ggml-*.bin"
    Delete "$INSTDIR\speech\ggml-*.bin.part"
    RMDir "$INSTDIR\speech"
    Delete "$INSTDIR\assistant\model.gguf"
    Delete "$INSTDIR\assistant\model.gguf.part"
    RMDir "$INSTDIR\assistant"
    RMDir "$INSTDIR"
  ${EndIf}
!macroend
