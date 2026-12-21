; Fino alla 0.3 l'app si chiamava GregCam ed era installata in un'altra cartella
; (es. %LOCALAPPDATA%\GregCam). Dopo l'installazione di GregCamSettings tolgo in
; silenzio la vecchia installazione, cosi non restano due app in "App installate",
; e se l'avvio al login era attivo lo riattivo per la nuova.
!macro NSIS_HOOK_POSTINSTALL
  Push $R0
  Push $R1
  Push $R2
  ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\GregCam" "InstallLocation"
  ${If} $R0 != ""
    ; InstallLocation e tra virgolette
    StrCpy $R1 $R0 1
    ${If} $R1 == '"'
      StrCpy $R0 $R0 -1 1
    ${EndIf}
    ReadRegStr $R2 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "GregCam"
    ${If} $R0 != $INSTDIR
    ${AndIf} ${FileExists} "$R0\uninstall.exe"
      ExecWait '"$R0\uninstall.exe" /S _?=$R0'
      Delete "$R0\uninstall.exe"
      RMDir "$R0"
    ${EndIf}
    ; Se il disinstallatore non c'era piu, tolgo almeno la voce da "App installate".
    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\GregCam"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "GregCam"
    ${If} $R2 != ""
      WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --hidden'
    ${EndIf}
  ${EndIf}
  Pop $R2
  Pop $R1
  Pop $R0
!macroend
