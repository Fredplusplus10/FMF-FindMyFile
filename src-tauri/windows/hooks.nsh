; "Delete the application data" also deletes the folder of the deletion cache, where the files
; the user removed are kept. If any is left, that folder stays: only its owner empties it.
!macro NSIS_HOOK_PREUNINSTALL
  Push $0
  Push $1
  ${If} $DeleteAppDataCheckboxState = 1
    FindFirst $0 $1 "$LOCALAPPDATA\${BUNDLEID}\cache\*"
    ${DoWhile} $1 != ""
      ${If} $1 != "."
      ${AndIf} $1 != ".."
      ${AndIf} $1 != "manifest.json"
      ${AndIf} $1 != "manifest.json.tmp"
      ${AndIf} $1 != "in-use.lock"
        StrCpy $DeleteAppDataCheckboxState 0
        ${ExitDo}
      ${EndIf}
      FindNext $0 $1
    ${Loop}
    FindClose $0
    ${If} $DeleteAppDataCheckboxState = 0
      MessageBox MB_OK|MB_ICONINFORMATION "La caché de borrado todavía guarda archivos tuyos, así que no se elimina:$\n$LOCALAPPDATA\${BUNDLEID}\cache$\n$\nThe deletion cache still holds files of yours, so it is kept." /SD IDOK
    ${EndIf}
  ${EndIf}
  Pop $1
  Pop $0
!macroend
