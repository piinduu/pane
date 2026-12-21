; Pane turns autostart on by itself, as a scheduled task the uninstaller does not know about, and
; writes a marker once it has. Both go, so that installing Pane again turns autostart on again.
!macro NSIS_HOOK_POSTUNINSTALL
  nsExec::Exec 'schtasks /Delete /TN "${PRODUCTNAME}" /F'
  Pop $0
  Delete "$LOCALAPPDATA\${BUNDLEID}\autostart-offered"
!macroend
