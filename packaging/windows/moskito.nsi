; Installateur Windows de Moskito (NSIS 3), construit aussi depuis Linux par
; packaging/rust/build-windows-cross.sh :
;   makensis -DVERSION=1.2.3 -DSOURCE=<dossier des fichiers> -DSORTIE=<setup.exe> moskito.nsi
;
; Installation pour le compte courant, sans droits d'administrateur. La
; désinstallation ne touche jamais aux connexions (%APPDATA%\Moskito).

Unicode true
!include "MUI2.nsh"

!define NOM "Moskito"
!define CLE "Software\Microsoft\Windows\CurrentVersion\Uninstall\Moskito"
; makensis se place dans le dossier du script.
!define ICONE "../../src/Moskito/Assets/moskito.ico"

Name "${NOM}"
OutFile "${SORTIE}"
InstallDir "$LOCALAPPDATA\Programs\${NOM}"
InstallDirRegKey HKCU "${CLE}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "${ICONE}"
!define MUI_UNICON "${ICONE}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Moskito.exe"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "English"

LangString NOM_APPLI ${LANG_FRENCH} "Moskito"
LangString NOM_APPLI ${LANG_ENGLISH} "Moskito"
LangString NOM_BUREAU ${LANG_FRENCH} "Raccourci sur le bureau"
LangString NOM_BUREAU ${LANG_ENGLISH} "Desktop shortcut"

Section "$(NOM_APPLI)"
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "${SOURCE}/*.*"
  WriteUninstaller "$INSTDIR\desinstaller.exe"
  CreateShortcut "$SMPROGRAMS\${NOM}.lnk" "$INSTDIR\Moskito.exe"
  WriteRegStr HKCU "${CLE}" "DisplayName" "${NOM}"
  WriteRegStr HKCU "${CLE}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${CLE}" "Publisher" "Projet Moskito"
  WriteRegStr HKCU "${CLE}" "DisplayIcon" "$INSTDIR\Moskito.exe"
  WriteRegStr HKCU "${CLE}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${CLE}" "UninstallString" '"$INSTDIR\desinstaller.exe"'
  WriteRegStr HKCU "${CLE}" "QuietUninstallString" '"$INSTDIR\desinstaller.exe" /S'
  WriteRegDWORD HKCU "${CLE}" "NoModify" 1
  WriteRegDWORD HKCU "${CLE}" "NoRepair" 1
SectionEnd

Section /o "$(NOM_BUREAU)"
  CreateShortcut "$DESKTOP\${NOM}.lnk" "$INSTDIR\Moskito.exe"
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\Moskito.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\GPL-3.0.txt"
  Delete "$INSTDIR\THIRD-PARTY-LICENSES.txt"
  Delete "$INSTDIR\desinstaller.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NOM}.lnk"
  Delete "$DESKTOP\${NOM}.lnk"
  DeleteRegKey HKCU "${CLE}"
SectionEnd
