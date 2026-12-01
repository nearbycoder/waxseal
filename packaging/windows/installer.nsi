; Waxseal installer: per-user (no administrator rights), Start menu shortcut, waxseal:// links,
; and an entry in Settings > Apps for uninstalling.
;
;   makensis /DVERSION=1.0.0-beta.1 /DSTAGE=<staged files> /DOUTFILE=<setup.exe> installer.nsi

Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
  !error "pass /DVERSION=x.y.z"
!endif
!ifndef STAGE
  !error "pass /DSTAGE=<directory with the staged files>"
!endif
!ifndef OUTFILE
  !define OUTFILE "Waxseal-${VERSION}-windows-x64-setup.exe"
!endif

!define APPNAME "Waxseal"
!define APPKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Waxseal"
!define SCHEMEKEY "Software\Classes\waxseal"

Name "${APPNAME}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\Waxseal"
InstallDirRegKey HKCU "Software\Waxseal" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
BrandingText "${APPNAME} ${VERSION}"

VIProductVersion "0.0.0.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APPNAME} installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 the Waxseal authors"

!define MUI_ICON "${STAGE}\waxseal.ico"
!define MUI_UNICON "${STAGE}\waxseal.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\waxseal.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open Waxseal"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${STAGE}\EULA.txt"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Waxseal" SecMain
  SectionIn RO
  ; A running copy keeps its files open; ask it to close first.
  nsExec::Exec 'taskkill /IM waxseal.exe'
  Sleep 500
  SetOutPath "$INSTDIR"
  File /r "${STAGE}\*.*"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\Waxseal" "InstallDir" "$INSTDIR"

  CreateShortcut "$SMPROGRAMS\Waxseal.lnk" "$INSTDIR\waxseal.exe" "" "$INSTDIR\waxseal.exe" 0

  ; Activation links from the purchase page: waxseal://activate?key=…
  WriteRegStr HKCU "${SCHEMEKEY}" "" "URL:Waxseal"
  WriteRegStr HKCU "${SCHEMEKEY}" "URL Protocol" ""
  WriteRegStr HKCU "${SCHEMEKEY}\DefaultIcon" "" "$INSTDIR\waxseal.exe,0"
  WriteRegStr HKCU "${SCHEMEKEY}\shell\open\command" "" '"$INSTDIR\waxseal.exe" "%1"'

  WriteRegStr HKCU "${APPKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${APPKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${APPKEY}" "Publisher" "${APPNAME}"
  WriteRegStr HKCU "${APPKEY}" "DisplayIcon" "$INSTDIR\waxseal.exe,0"
  WriteRegStr HKCU "${APPKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${APPKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${APPKEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegStr HKCU "${APPKEY}" "URLInfoAbout" "https://nearbycoder.github.io/waxseal-site/"
  WriteRegDWORD HKCU "${APPKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${APPKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${APPKEY}" "EstimatedSize" "$0"
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /IM waxseal.exe'
  Sleep 500
  Delete "$SMPROGRAMS\Waxseal.lnk"
  ; Only the program: meetings, settings and downloaded models stay in the user's profile.
  RMDir /r "$INSTDIR"
  ; Remove the link handler only if it still points here.
  ReadRegStr $0 HKCU "${SCHEMEKEY}\shell\open\command" ""
  StrCmp $0 '"$INSTDIR\waxseal.exe" "%1"' 0 +2
    DeleteRegKey HKCU "${SCHEMEKEY}"
  DeleteRegKey HKCU "${APPKEY}"
  DeleteRegKey HKCU "Software\Waxseal"
SectionEnd
