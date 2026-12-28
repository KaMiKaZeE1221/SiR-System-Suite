; SiR System Suite installer (NSIS 3, Unicode).
; Built by scripts/build-installer.ps1, which passes:
;   /DVERSION=0.1.0 /DVIVERSION=0.1.0.0 /DSRCDIR=<target\release> /DROOTDIR=<repo root> /DOUTFILE=<setup.exe>
;
; Installs beside SiR System Monitor, SiR Task Manager and SiR Latency Monitor: its own
; folder, registry keys, shortcuts, scheduled task and settings, and it never stops or
; changes those apps.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "x64.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "WordFunc.nsh"

; Version of sensor-host\PawnIO_setup.exe bundled in this installer.
!define PAWNIO_VERSION "2.2.0.0"
!define PAWNIO_UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO"

!define APPNAME "SiR System Suite"
!define EXENAME "sir-system-suite.exe"
!define PUBLISHER "SiR_KaMiKaZeE"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\SiRSystemSuite"
!define APPKEY "Software\SiR System Suite"
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"

Name "${APPNAME}"
OutFile "${OUTFILE}"
InstallDir "$PROGRAMFILES64\${APPNAME}"
InstallDirRegKey HKLM "${APPKEY}" "InstallDir"
RequestExecutionLevel admin
BrandingText "${APPNAME} ${VERSION}"

VIProductVersion "${VIVERSION}"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APPNAME} Setup"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "LegalCopyright" "${PUBLISHER}"

!define MUI_ICON "${ROOTDIR}\installer\suite.ico"
!define MUI_UNICON "${ROOTDIR}\installer\suite.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_WELCOMEPAGE_TEXT "This installs ${APPNAME} ${VERSION}: System Monitor, Task Manager and Latency Monitor in one app.$\r$\n$\r$\nIt installs alongside the separate SiR apps and does not change or remove them. On its first start it copies their settings so you can pick up where you left off.$\r$\n$\r$\nClick Next to continue."
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APPNAME}"
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchAsUser

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${ROOTDIR}\LICENSE.txt"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; Stops processes of this install only, by their path, so the separate SiR apps
; (which run the same sensor collector and packet engine names) keep running.
!macro STOP_OWN_PROCESSES
  nsExec::Exec `"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -Command "$$d='$INSTDIR'; Get-Process -Name 'PulseNetworkEngine','SiR.SensorHost','SiR.Watchdog','PresentMon' -ErrorAction SilentlyContinue | Where-Object { $$_.Path -and $$_.Path.StartsWith($$d, [StringComparison]::OrdinalIgnoreCase) } | Stop-Process -Force -ErrorAction SilentlyContinue"`
!macroend

; Ask a running copy to save settings and return fans to BIOS control, then wait for it.
!macro CLOSE_RUNNING_APP
  IfFileExists "$INSTDIR\${EXENAME}" 0 +2
    ExecWait '"$INSTDIR\${EXENAME}" --sir-quit'
  StrCpy $R1 0
  ${Do}
    nsExec::ExecToStack 'cmd.exe /c tasklist /FI "IMAGENAME eq ${EXENAME}" /NH | find /I "${EXENAME}"'
    Pop $R0
    Pop $R2
    ${If} $R0 != 0
      ${Break}
    ${EndIf}
    IntOp $R1 $R1 + 1
    ${If} $R1 > 30
      nsExec::Exec 'taskkill.exe /F /IM "${EXENAME}"'
      Sleep 1500
      ${Break}
    ${EndIf}
    Sleep 500
  ${Loop}
  !insertmacro STOP_OWN_PROCESSES
  Sleep 500
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "${APPNAME} requires 64-bit Windows 10 or later."
    Abort
  ${EndIf}
  SetRegView 64
FunctionEnd

Function un.onInit
  SetRegView 64
FunctionEnd

Function LaunchAsUser
  ; Launch through Explorer so the app starts with the user's normal (non-elevated) rights.
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\${EXENAME}"'
FunctionEnd

Section "!${APPNAME} (required)" SecCore
  SectionIn RO
  !insertmacro CLOSE_RUNNING_APP
  SetOutPath "$INSTDIR"
  File "${SRCDIR}\${EXENAME}"
  File "${ROOTDIR}\LICENSE.txt"
  File "${ROOTDIR}\THIRD_PARTY_NOTICES.md"
  RMDir /r "$INSTDIR\sensor-host"
  SetOutPath "$INSTDIR\sensor-host"
  File /r "${SRCDIR}\sensor-host\*.*"
  SetOutPath "$INSTDIR\framecap"
  File "${SRCDIR}\framecap\sir_framecap64.dll"
  File "${SRCDIR}\framecap\sir_framecap32.dll"
  File "${SRCDIR}\framecap\sir-framecap-inject32.exe"
  SetOutPath "$INSTDIR\network-engine"
  SetOverwrite ifdiff
  File "${SRCDIR}\network-engine\PulseNetworkEngine.exe"
  File "${SRCDIR}\network-engine\WinDivert.dll"
  File "${SRCDIR}\network-engine\WinDivert64.sys"
  File "${SRCDIR}\network-engine\WinDivert-LICENSE.txt"
  SetOverwrite on
  SetOutPath "$INSTDIR"

  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKLM "${APPKEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKLM "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINSTKEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKLM "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\${EXENAME}"
  WriteRegStr HKLM "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKLM "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKLM "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINSTKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKLM "${UNINSTKEY}" "EstimatedSize" "$0"
SectionEnd

Section "Start menu shortcut" SecStartMenu
  SetShellVarContext all
  CreateShortcut "$SMPROGRAMS\${APPNAME}.lnk" "$INSTDIR\${EXENAME}" "" "$INSTDIR\${EXENAME}" 0
SectionEnd

Section "Desktop shortcut" SecDesktop
  SetShellVarContext all
  CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXENAME}" "" "$INSTDIR\${EXENAME}" 0
SectionEnd

Section "Install or update the PawnIO hardware driver" SecPawnIO
  SetRegView 64
  ReadRegStr $1 HKLM "${PAWNIO_UNINSTKEY}" "DisplayVersion"
  ReadRegStr $2 HKLM "${PAWNIO_UNINSTKEY}" "QuietUninstallString"
  ${If} $2 == ""
    ReadRegStr $2 HKLM "${PAWNIO_UNINSTKEY}" "UninstallString"
    ${If} $2 != ""
      StrCpy $2 "$2 -silent"
    ${EndIf}
  ${EndIf}
  ${If} $1 != ""
    ; 0 = same version, 1 = installed is newer, 2 = bundled is newer.
    ${VersionCompare} $1 "${PAWNIO_VERSION}" $3
    ${If} $3 != 2
      DetailPrint "PawnIO $1 is already installed and up to date."
      Goto pawnio_done
    ${EndIf}
    ; PawnIO's setup refuses to install over an existing copy, so remove the older one
    ; first. Only this install's collector is stopped; another SiR app may still hold
    ; the driver, in which case Windows finishes the update after a restart.
    !insertmacro STOP_OWN_PROCESSES
    Sleep 1000
    ${If} $2 != ""
      DetailPrint "Removing PawnIO $1 before installing ${PAWNIO_VERSION}..."
      ExecWait '$2' $0
      DetailPrint "PawnIO uninstaller returned $0."
      Sleep 1500
    ${EndIf}
  ${EndIf}
  DetailPrint "Installing PawnIO ${PAWNIO_VERSION} hardware access driver..."
  ExecWait '"$INSTDIR\sensor-host\PawnIO_setup.exe" -install -silent' $0
  ; PawnIO.Setup 2.2+ returns DOS error codes: 0 success, 3010/1641 success with restart required.
  ${If} $0 == 3010
  ${OrIf} $0 == 1641
    SetRebootFlag true
  ${ElseIf} $0 != 0
    DetailPrint "PawnIO installer returned $0. You can retry later from Settings > Monitor > Sensor Sources."
  ${EndIf}
  pawnio_done:
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} "The suite, its sensor collector and its WinDivert packet engine for Network Control."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStartMenu} "Add a Start menu shortcut."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Add a desktop shortcut."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecPawnIO} "Install or update PawnIO 2.2.0, the signed kernel driver used for CPU package power, motherboard and fan sensors. Skipped when it is already up to date."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  !insertmacro CLOSE_RUNNING_APP
  ; Put back any frame limit SiR set in the graphics driver.
  IfFileExists "$INSTDIR\${EXENAME}" 0 +2
    ExecWait '"$INSTDIR\${EXENAME}" --sir-restore-driver-caps'
  File "/oname=$PLUGINSDIR\uninstall-cleanup.ps1" "${ROOTDIR}\installer\uninstall-cleanup.ps1"
  nsExec::Exec '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File "$PLUGINSDIR\uninstall-cleanup.ps1" -InstallDir "$INSTDIR"'
  SetShellVarContext all
  Delete "$SMPROGRAMS\${APPNAME}.lnk"
  Delete "$DESKTOP\${APPNAME}.lnk"
  ; Start with Windows entry, only when it points at this install.
  ReadRegStr $0 HKCU "${RUNKEY}" "${APPNAME}"
  ${If} $0 != ""
    ${WordFind} $0 "$INSTDIR\${EXENAME}" "E+1{" $1
    ${IfNot} ${Errors}
      DeleteRegValue HKCU "${RUNKEY}" "${APPNAME}"
    ${EndIf}
  ${EndIf}
  Delete "$INSTDIR\${EXENAME}"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir /r "$INSTDIR\sensor-host"
  RMDir /r "$INSTDIR\network-engine"
  RMDir /r "$INSTDIR\framecap"
  ReadEnvStr $0 "ProgramData"
  RMDir /r "$0\SiR System Suite\framecap"
  Delete "$0\SiR System Suite\driver-caps.json"
  RMDir "$0\SiR System Suite"
  RMDir /r "$INSTDIR\Logs"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\com.sir.systemsuite"
  DeleteRegKey HKLM "${UNINSTKEY}"
  DeleteRegKey HKLM "${APPKEY}"
  ; Settings in %APPDATA%\SiR System Suite and the shared PawnIO driver are left in place.
SectionEnd
