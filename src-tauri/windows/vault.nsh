; Tauri's NSIS template uses these flags again when removing the data directory.
; Ask before removing any files so the user can still launch the app to back up.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ; /DELETEAPPDATA can also set the flag without showing the checkbox.
    ${If} ${Silent}
    ${OrIf} $PassiveMode = 1
      SetErrorLevel 1
      Quit
    ${EndIf}

    Push $R0
    ${If} $LANGUAGE = ${LANG_SIMPCHINESE}
      StrCpy $R0 "确定要卸载并永久删除当前 Windows 用户的本地密码本吗？$\r$\n$\r$\n安装版和免安装版共用这个密码本。没有备份将无法恢复。$\r$\n$\r$\n如果尚未在应用外保存并验证加密备份，请选择“否”退出卸载。"
    ${Else}
      StrCpy $R0 "Uninstall and permanently delete this Windows user's local vault?$\r$\n$\r$\nThe installed and portable apps share this vault. You cannot recover it without a backup.$\r$\n$\r$\nChoose No to cancel unless you have saved and verified an encrypted backup outside the app."
    ${EndIf}
    MessageBox MB_ICONEXCLAMATION|MB_YESNO|MB_DEFBUTTON2 "$R0" IDYES sv_delete_confirmed
    SetErrorLevel 1
    Quit
    sv_delete_confirmed:
    Pop $R0
  ${EndIf}
!macroend
