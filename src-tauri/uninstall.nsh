; Takes the app out of the browsers' lists of helper programs. Skipped while updating.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\com.ytdlpui.link"
    DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\com.ytdlpui.link"
    DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.ytdlpui.link"
    DeleteRegKey HKCU "Software\Chromium\NativeMessagingHosts\com.ytdlpui.link"
    DeleteRegKey HKCU "Software\Vivaldi\NativeMessagingHosts\com.ytdlpui.link"
    DeleteRegKey HKCU "Software\Mozilla\NativeMessagingHosts\com.ytdlpui.link"
  ${EndIf}
!macroend
