!macro NSIS_HOOK_PREINSTALL
  StrCpy $INSTDIR "$PROGRAMFILES64\AQQUMA VPN"
!macroend
!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --register-admin-task' $0
  ${If} $0 != 0
    MessageBox MB_ICONEXCLAMATION|MB_OK "Не удалось настроить запуск AQQUMA VPN без повторных запросов. Приложение будет запрашивать права администратора при запуске. Установите его в Program Files\AQQUMA VPN."
  ${EndIf}
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --remove-admin-task'
!macroend
