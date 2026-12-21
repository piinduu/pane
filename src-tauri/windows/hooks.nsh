; Pane turns autostart on by itself, as a scheduled task the uninstaller does not know about.
!macro NSIS_HOOK_POSTUNINSTALL
  nsExec::Exec 'schtasks /Delete /TN "${PRODUCTNAME}" /F'
  Pop $0
!macroend
