; The `limita` command: on the user's PATH, and in the Start menu next to the app.
; The program edits PATH itself, because NSIS strings are too short for a long one.

; An open command cannot be overwritten, only renamed. The old copy goes with the next
; update if it is still running.
!macro NSIS_HOOK_PREINSTALL
  Delete "$INSTDIR\cli\limita.old.exe"
  Rename "$INSTDIR\cli\limita.exe" "$INSTDIR\cli\limita.old.exe"
  ClearErrors
!macroend

!macro NSIS_HOOK_POSTINSTALL
  Delete "$INSTDIR\cli\limita.old.exe"
  ClearErrors
  Push $0
  nsExec::Exec '"$INSTDIR\cli\limita.exe" path add'
  Pop $0
  CreateShortcut "$SMPROGRAMS\Limita CLI.lnk" "$INSTDIR\cli\limita.exe"
  Pop $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Push $0
  nsExec::Exec '"$INSTDIR\cli\limita.exe" path remove'
  Pop $0
  Delete "$SMPROGRAMS\Limita CLI.lnk"
  Delete "$INSTDIR\cli\limita.old.exe"
  Pop $0
!macroend
