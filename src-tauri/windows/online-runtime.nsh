!define NEXTGENY_SCRIPTS "${__FILEDIR__}\..\..\scripts"

LangString NextgenyPreparingRuntime 1033 "Downloading and verifying the nextgenY media engines..."
LangString NextgenyPreparingRuntime 1049 "Загружаются и проверяются компоненты nextgenY..."
LangString NextgenyRuntimeFailed 1033 "Could not prepare the media engines. See the installation details and try again."
LangString NextgenyRuntimeFailed 1049 "Не удалось подготовить компоненты. Проверьте подробности установки и повторите попытку."

!macro NEXTGENY_CHECK_RESULT
  Pop $0
  Pop $1
  DetailPrint "$1"
  ${If} $0 != "0"
    FileOpen $2 "$TEMP\nextgenY-Setup-error.log" w
    FileWrite $2 "PowerShell exited with $0.$\r$\n$1"
    FileClose $2
    DetailPrint "$(NextgenyRuntimeFailed)"
    IfSilent +2
    MessageBox MB_ICONSTOP "$(NextgenyRuntimeFailed)"
    SetErrorLevel 1
    Abort
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  DetailPrint "$(NextgenyPreparingRuntime)"
  InitPluginsDir
  SetOutPath "$PLUGINSDIR\scripts"
  File "${NEXTGENY_SCRIPTS}\Prepare-Components.ps1"
  File "${NEXTGENY_SCRIPTS}\components.json"
  SetOutPath "$PLUGINSDIR"
  File "${NEXTGENY_SCRIPTS}\Install-Windows-Runtime.ps1"
  nsExec::ExecToStack '"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\scripts\Prepare-Components.ps1"'
  !insertmacro NEXTGENY_CHECK_RESULT
  SetOutPath "$INSTDIR"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  nsExec::ExecToStack '"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\Install-Windows-Runtime.ps1" -InstallDirectory "$INSTDIR\."'
  !insertmacro NEXTGENY_CHECK_RESULT
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Delete "$INSTDIR\runtime\components.json"
  Delete "$INSTDIR\runtime\deno.exe"
  Delete "$INSTDIR\runtime\ffmpeg.exe"
  Delete "$INSTDIR\runtime\ffprobe.exe"
  Delete "$INSTDIR\runtime\yt-dlp.exe"
  Delete "$INSTDIR\runtime\licenses\Deno.txt"
  Delete "$INSTDIR\runtime\licenses\FFmpeg-GPL.txt"
  Delete "$INSTDIR\runtime\licenses\FFmpeg-README.txt"
  Delete "$INSTDIR\runtime\licenses\yt-dlp.txt"
  RMDir "$INSTDIR\runtime\licenses"
  RMDir "$INSTDIR\runtime"
!macroend
