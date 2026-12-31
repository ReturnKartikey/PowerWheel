; PowerWheel RS — Native Windows Installer & Uninstaller (NSIS 3.13)
; 100% pure Rust payload, zero WebView2 bootstrapper required.
; Build via: installer\build-installer.ps1

Unicode True
ManifestDPIAware true

!ifndef APP_VERSION
  !define APP_VERSION "2.0.0-beta.1"
!endif
!ifndef APP_NUMERIC_VERSION
  !define APP_NUMERIC_VERSION "2.0.0.0"
!endif

!define APP_NAME "PowerWheel RS"
!define APP_EXE "powerwheel-rs.exe"
!define APP_PUBLISHER "PowerWheel RS"
!define APP_ID "PowerWheelRS"
!define APP_DIR "$LOCALAPPDATA\Programs\${APP_ID}"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_ID}"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define OPENWITH_KEY "Software\Classes\Applications\${APP_EXE}"
!define SRC_EXE "..\target\release\${APP_EXE}"
!define SRC_ICON "..\assets\icon.ico"
!define OUT_DIR "..\dist"
!define OUT_FILE "${OUT_DIR}\powerwheel-rs-setup-v${APP_VERSION}-x64.exe"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "${OUT_FILE}"
InstallDir "${APP_DIR}"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 32
BrandingText "${APP_NAME} v${APP_VERSION} — Pure Rust (No WebView2)"

VIProductVersion "${APP_NUMERIC_VERSION}"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey "FileDescription" "${APP_NAME} Setup (Pure Rust)"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 ReturnKartikey (GPL-3.0-only)"

; Modern UI 2
!include "MUI2.nsh"
!include "FileFunc.nsh"

!define MUI_ABORTWARNING
!define MUI_ICON "${SRC_ICON}"
!define MUI_UNICON "${SRC_ICON}"
!define MUI_COMPONENTSPAGE_SMALLDESC

; Branded PowerWheel RS wizard graphics
!define MUI_WELCOMEFINISHPAGE_BITMAP "sidebar.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "sidebar.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP "header.bmp"
!define MUI_HEADERIMAGE_UNBITMAP "header.bmp"

; Finish page checkboxes: Launch app + optional Desktop shortcut
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Create Desktop shortcut"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION CreateDesktopShortcut

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Var SyncContextMenu
Var SyncAutoStart

; Helper: gracefully stop running instance before overwrite/remove
!macro StopRunningApp
  nsExec::ExecToLog 'taskkill /IM "${APP_EXE}" /F'
  Sleep 250
!macroend

Function CreateDesktopShortcut
  CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "--batch" "$INSTDIR\${APP_EXE}" 0
FunctionEnd

Function SyncSettingsJson
  ; Preserve existing %APPDATA%\PowerWheelRS\settings.json and only update selected checkboxes
  ; Note: $$ escapes PowerShell '$' variables inside NSIS strings
  nsExec::ExecToLog 'powershell -NoProfile -ExecutionPolicy Bypass -Command "$$dir = Join-Path $$env:APPDATA ''${APP_ID}''; New-Item -ItemType Directory -Force -Path $$dir | Out-Null; $$p = Join-Path $$dir ''settings.json''; if (Test-Path $$p) { $$cfg = Get-Content $$p -Raw | ConvertFrom-Json } else { $$cfg = [pscustomobject]@{} }; if (''$SyncContextMenu'' -eq ''1'') { $$cfg | Add-Member -NotePropertyName explorerContextMenu -NotePropertyValue $$true -Force }; if (''$SyncAutoStart'' -eq ''1'') { $$cfg | Add-Member -NotePropertyName launchAtLogin -NotePropertyValue $$true -Force }; $$cfg | ConvertTo-Json -Depth 10 | Set-Content -Path $$p -Encoding UTF8"'
FunctionEnd

Section "${APP_NAME} (required)" SecCore
  SectionIn RO
  StrCpy $SyncContextMenu "0"
  StrCpy $SyncAutoStart "0"

  ; Stop any running copy so upgrades never hit file-in-use errors
  !insertmacro StopRunningApp

  SetOutPath "$INSTDIR"
  File "${SRC_EXE}"
  File /oname=icon.ico "${SRC_ICON}"

  ; Write uninstaller
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Start Menu shortcuts
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "--batch" "$INSTDIR\${APP_EXE}" 0
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME} Settings.lnk" "$INSTDIR\${APP_EXE}" "--settings" "$INSTDIR\${APP_EXE}" 0
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\uninstall.exe"

  ; Register in Windows Settings -> Apps -> Installed apps (HKCU, zero UAC)
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"
SectionEnd

Section /o "Explorer right-click menu" SecContextMenu
  StrCpy $SyncContextMenu "1"
  ; Isolated under PowerWheelRS so it never collides with original PowerWheel
  WriteRegStr HKCU "Software\Classes\*\shell\${APP_ID}" "MUIVerb" "${APP_NAME}"
  WriteRegStr HKCU "Software\Classes\*\shell\${APP_ID}" "Icon" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "Software\Classes\*\shell\${APP_ID}\command" "" '"$INSTDIR\${APP_EXE}" "%1"'

  WriteRegStr HKCU "Software\Classes\Directory\shell\${APP_ID}" "MUIVerb" "${APP_NAME}"
  WriteRegStr HKCU "Software\Classes\Directory\shell\${APP_ID}" "Icon" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "Software\Classes\Directory\shell\${APP_ID}\command" "" '"$INSTDIR\${APP_EXE}" --batch "%1"'
SectionEnd

Section /o "Register in 'Open with' menu" SecOpenWith
  WriteRegStr HKCU "${OPENWITH_KEY}" "FriendlyAppName" "${APP_NAME}"
  WriteRegStr HKCU "${OPENWITH_KEY}\DefaultIcon" "" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "${OPENWITH_KEY}\shell\open\command" "" '"$INSTDIR\${APP_EXE}" --batch "%1"'
  ; Supported common media/document/subtitle formats
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".png" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".jpg" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".jpeg" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".webp" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".avif" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".heic" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".bmp" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".tiff" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".gif" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".svg" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".pdf" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".mp4" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".mov" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".mkv" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".webm" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".mp3" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".wav" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".flac" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".m4a" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".ogg" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".srt" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".vtt" ""
  WriteRegStr HKCU "${OPENWITH_KEY}\SupportedTypes" ".ass" ""
SectionEnd

Section /o "Start at Windows login" SecAutoStart
  StrCpy $SyncAutoStart "1"
  WriteRegStr HKCU "${RUN_KEY}" "${APP_ID}" '"$INSTDIR\${APP_EXE}"'
SectionEnd

Section "-SyncSettings"
  StrCmp "$SyncContextMenu$SyncAutoStart" "00" +2
  Call SyncSettingsJson
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} "Installs ${APP_NAME} v${APP_VERSION}, Start Menu shortcuts, and the uninstaller."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecContextMenu} "Adds a ${APP_NAME} option when right-clicking files or folders in File Explorer (and syncs Settings)."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecOpenWith} "Registers ${APP_NAME} in Windows 'Open with' for images, PDFs, videos, audio, and subtitles."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecAutoStart} "Starts ${APP_NAME} automatically in the system tray when you sign in to Windows (and syncs Settings)."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  ; Stop running instance cleanly before deleting files
  !insertmacro StopRunningApp

  ; Remove shortcuts
  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME} Settings.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  ; Remove auto-start, 'Open with', and isolated Explorer context menu keys
  DeleteRegValue HKCU "${RUN_KEY}" "${APP_ID}"
  DeleteRegKey HKCU "Software\Classes\*\shell\${APP_ID}"
  DeleteRegKey HKCU "Software\Classes\Directory\shell\${APP_ID}"
  DeleteRegKey HKCU "${OPENWITH_KEY}"

  ; Remove Add/Remove Programs registration
  DeleteRegKey HKCU "${UNINST_KEY}"

  ; Remove installed binaries
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  ; Prompt before removing user settings & diagnostics (skipped in silent /S mode)
  IfSilent skip_userdata
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 \
      "Also delete your ${APP_NAME} settings and diagnostic logs?$\r$\n$\r$\n(Keep them if you plan to reinstall or upgrade later.)" \
      IDNO skip_userdata
    RMDir /r "$APPDATA\${APP_ID}"
    RMDir /r "$TEMP\${APP_ID}-Diagnostics"
  skip_userdata:
SectionEnd
