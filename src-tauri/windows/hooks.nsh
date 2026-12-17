; Tauri NSIS hooks (bundle.windows.nsis.installerHooks in tauri.conf.json).

; Before the files go, the studio removes its script host's AppContainer profile (studio-script,
; docs/script-abi.md, Isolation). It exits 0 even when there is nothing to remove.
!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --script-host-cleanup'
!macroend
