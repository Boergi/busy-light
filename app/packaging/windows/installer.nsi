; NSIS-Installer für Busy Light (UTF-8). Aufruf über build-windows.sh:
;   makensis -INPUTCHARSET UTF8 -DVERSION=x.y.z -DEXE=<busylight.exe> -DICON=<busylight.ico> -DOUTFILE=<setup.exe> installer.nsi
Unicode true
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "x64.nsh"

!define APPNAME "Busy Light"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\BusyLight"

Name "${APPNAME}"
OutFile "${OUTFILE}"
InstallDir "$PROGRAMFILES64\${APPNAME}"
InstallDirRegKey HKLM "${UNINSTKEY}" "InstallLocation"
RequestExecutionLevel admin
BrandingText "${APPNAME} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1031 "ProductName" "${APPNAME}"
VIAddVersionKey /LANG=1031 "FileDescription" "${APPNAME} Setup"
VIAddVersionKey /LANG=1031 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1031 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1031 "LegalCopyright" "${APPNAME}"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\busylight.exe"
!define MUI_FINISHPAGE_RUN_TEXT "${APPNAME} jetzt starten"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "German"

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_ICONSTOP "${APPNAME} benötigt ein 64-Bit-Windows."
        Abort
    ${EndIf}
    SetRegView 64
FunctionEnd

Function un.onInit
    SetRegView 64
FunctionEnd

Section "Installieren"
    ; Laufende Instanz beenden, sonst ist busylight.exe gesperrt
    nsExec::Exec 'taskkill /IM busylight.exe /F'
    Sleep 500

    SetOutPath "$INSTDIR"
    File "/oname=busylight.exe" "${EXE}"
    WriteUninstaller "$INSTDIR\Deinstallieren.exe"

    CreateShortcut "$SMPROGRAMS\${APPNAME}.lnk" "$INSTDIR\busylight.exe" "" "$INSTDIR\busylight.exe" 0

    WriteRegStr HKLM "${UNINSTKEY}" "DisplayName" "${APPNAME}"
    WriteRegStr HKLM "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKLM "${UNINSTKEY}" "Publisher" "${APPNAME}"
    WriteRegStr HKLM "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\busylight.exe"
    WriteRegStr HKLM "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKLM "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Deinstallieren.exe"'
    WriteRegStr HKLM "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\Deinstallieren.exe" /S'
    WriteRegDWORD HKLM "${UNINSTKEY}" "NoModify" 1
    WriteRegDWORD HKLM "${UNINSTKEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
    nsExec::Exec 'taskkill /IM busylight.exe /F'
    Sleep 500

    Delete "$SMPROGRAMS\${APPNAME}.lnk"
    Delete "$INSTDIR\busylight.exe"
    Delete "$INSTDIR\Deinstallieren.exe"
    RMDir "$INSTDIR"

    ; Autostart-Eintrag der App („Bei Anmeldung starten“) entfernen
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "BusyLight"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "BusyLight"

    DeleteRegKey HKLM "${UNINSTKEY}"
    ; Die Einstellungen in %APPDATA%\busylight bleiben erhalten.
SectionEnd
