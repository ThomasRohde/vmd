; VMD — Ultra-Fast Native Markdown Viewer & Editor
; Per-user Windows Installer (NSIS Modern UI 2, zero UAC required)

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"

!define APP_NAME "VMD"
!define APP_DISPLAY_NAME "VMD — Native Markdown & Agentic Sidecar"
!ifndef APP_VERSION
    !define APP_VERSION "1.12.0"
!endif
!define APP_PUBLISHER "Thomas Rohde"
!define APP_URL "https://github.com/ThomasRohde/vmd"
!define APP_EXE "vmd.exe"
!define PROG_ID "VMD.MarkdownFile"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_NAME}"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "..\dist\VMD-Setup-${APP_VERSION}-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\${APP_NAME}"
InstallDirRegKey HKCU "Software\${APP_NAME}" "InstallDir"
RequestExecutionLevel user
Unicode True
SetCompressor /SOLID lzma

; Modern UI configuration
!define MUI_ABORTWARNING
!define MUI_ICON "..\assets\vmd.ico"
!define MUI_UNICON "..\assets\vmd.ico"
!define MUI_WELCOMEPAGE_TITLE "Welcome to ${APP_NAME} ${APP_VERSION} Setup"
!define MUI_WELCOMEPAGE_TEXT "This wizard will install ${APP_DISPLAY_NAME} for the current user.$\r$\n$\r$\nVMD is a GPU-accelerated native Markdown viewer and editor with pure-Rust Mermaid diagrams, instant cold-opening, and a VS Code-inspired workspace.$\r$\n$\r$\nClick Next to continue."
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"

; Installer pages
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

; Uninstaller pages
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; Helper macro to register a Markdown extension with VMD
!macro RegisterMarkdownExt EXT
    WriteRegStr HKCU "Software\Classes\${EXT}\OpenWithProgids" "${PROG_ID}" ""
    WriteRegStr HKCU "Software\Classes\${EXT}" "" "${PROG_ID}"
!macroend

!macro UnregisterMarkdownExt EXT
    DeleteRegValue HKCU "Software\Classes\${EXT}\OpenWithProgids" "${PROG_ID}"
    ReadRegStr $0 HKCU "Software\Classes\${EXT}" ""
    ${If} $0 == "${PROG_ID}"
        DeleteRegValue HKCU "Software\Classes\${EXT}" ""
    ${EndIf}
!macroend

; ============================================================================
; Sections
; ============================================================================

Section "!VMD Application (required)" SecCore
    SectionIn RO

    ; Gracefully close any running VMD instance (including minimized-to-tray) before overwriting
    ; Avoid /T (tree kill) so an auto-updater helper spawned by VMD is never terminated.
    DetailPrint "Closing running VMD instances..."
    nsExec::Exec '"$SYSDIR\taskkill.exe" /IM ${APP_EXE}'
    Pop $0
    Sleep 500
    nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM ${APP_EXE}'
    Pop $0
    Sleep 300

    SetOutPath "$INSTDIR"
    File "..\target\release\${APP_EXE}"
    File "..\assets\vmd.ico"
    File "..\assets\vmd_150.png"
    File "..\assets\vmd_44.png"
    File "..\shell-ext\target\release\vmd_explorer_command.dll"
    File "AppxManifest.xml"
    File "..\README.md"

    ; Native console CLI launcher on PATH (synchronous stdout/stderr/exit codes for agents & terminals)
    SetOutPath "$INSTDIR\bin"
    File "/oname=${APP_EXE}" "..\target\release\vmd-cli.exe"

    SetOutPath "$INSTDIR\examples"
    File "..\examples\showcase.md"

    ; Store installation directory
    WriteRegStr HKCU "Software\${APP_NAME}" "InstallDir" "$INSTDIR"
    WriteRegStr HKCU "Software\${APP_NAME}" "Version" "${APP_VERSION}"

    ; App Paths registration (enables Win+R -> vmd)
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\App Paths\${APP_EXE}" "" "$INSTDIR\${APP_EXE}"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\App Paths\${APP_EXE}" "Path" "$INSTDIR"

    ; Application Capabilities for Windows Default Apps
    WriteRegStr HKCU "Software\${APP_NAME}\Capabilities" "ApplicationName" "${APP_NAME}"
    WriteRegStr HKCU "Software\${APP_NAME}\Capabilities" "ApplicationDescription" "Ultra-fast native Markdown viewer and editor with pure-Rust Mermaid diagrams"
    WriteRegStr HKCU "Software\${APP_NAME}\Capabilities\FileAssociations" ".md" "${PROG_ID}"
    WriteRegStr HKCU "Software\${APP_NAME}\Capabilities\FileAssociations" ".markdown" "${PROG_ID}"
    WriteRegStr HKCU "Software\${APP_NAME}\Capabilities\FileAssociations" ".mdown" "${PROG_ID}"
    WriteRegStr HKCU "Software\${APP_NAME}\Capabilities\FileAssociations" ".mkd" "${PROG_ID}"
    WriteRegStr HKCU "Software\${APP_NAME}\Capabilities\FileAssociations" ".mdx" "${PROG_ID}"
    WriteRegStr HKCU "Software\RegisteredApplications" "${APP_NAME}" "Software\${APP_NAME}\Capabilities"

    ; ProgID registration
    WriteRegStr HKCU "Software\Classes\${PROG_ID}" "" "Markdown Document"
    WriteRegStr HKCU "Software\Classes\${PROG_ID}\DefaultIcon" "" "$INSTDIR\vmd.ico,0"
    WriteRegStr HKCU "Software\Classes\${PROG_ID}\shell\open" "" "Open with ${APP_NAME}"
    WriteRegStr HKCU "Software\Classes\${PROG_ID}\shell\open\command" "" '"$INSTDIR\${APP_EXE}" "%1"'

    ; Write uninstaller
    WriteUninstaller "$INSTDIR\Uninstall.exe"

    ; Add/Remove Programs (Apps & Features) entry
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    IntFmt $0 "0x%08X" $0
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_DISPLAY_NAME}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
    WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
    WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "${APP_URL}"
    WriteRegStr HKCU "${UNINST_KEY}" "URLUpdateInfo" "${APP_URL}/releases"
    WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\vmd.ico"
    WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
    WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Associate Markdown files (.md, .markdown, .mdx)" SecAssoc
    !insertmacro RegisterMarkdownExt ".md"
    !insertmacro RegisterMarkdownExt ".markdown"
    !insertmacro RegisterMarkdownExt ".mdown"
    !insertmacro RegisterMarkdownExt ".mkd"
    !insertmacro RegisterMarkdownExt ".mdx"

    ; Notify Windows Shell so Explorer icons & associations update immediately
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

Section 'Add "Open in VMD" Explorer Context Menu' SecContextMenu
    ; Right-click on any file
    WriteRegStr HKCU "Software\Classes\*\shell\OpenWithVMD" "" "Open in ${APP_NAME}"
    WriteRegStr HKCU "Software\Classes\*\shell\OpenWithVMD" "Icon" "$INSTDIR\vmd.ico"
    WriteRegStr HKCU "Software\Classes\*\shell\OpenWithVMD\command" "" '"$INSTDIR\${APP_EXE}" "%1"'

    ; Right-click on a folder
    WriteRegStr HKCU "Software\Classes\Directory\shell\OpenWithVMD" "" "Open in ${APP_NAME}"
    WriteRegStr HKCU "Software\Classes\Directory\shell\OpenWithVMD" "Icon" "$INSTDIR\vmd.ico"
    WriteRegStr HKCU "Software\Classes\Directory\shell\OpenWithVMD\command" "" '"$INSTDIR\${APP_EXE}" "%V"'

    ; Right-click inside folder background
    WriteRegStr HKCU "Software\Classes\Directory\Background\shell\OpenWithVMD" "" "Open in ${APP_NAME}"
    WriteRegStr HKCU "Software\Classes\Directory\Background\shell\OpenWithVMD" "Icon" "$INSTDIR\vmd.ico"
    WriteRegStr HKCU "Software\Classes\Directory\Background\shell\OpenWithVMD\command" "" '"$INSTDIR\${APP_EXE}" "%V"'

    ; Right-click on a drive
    WriteRegStr HKCU "Software\Classes\Drive\shell\OpenWithVMD" "" "Open in ${APP_NAME}"
    WriteRegStr HKCU "Software\Classes\Drive\shell\OpenWithVMD" "Icon" "$INSTDIR\vmd.ico"
    WriteRegStr HKCU "Software\Classes\Drive\shell\OpenWithVMD\command" "" '"$INSTDIR\${APP_EXE}" "%V"'

    ; Register Windows 11 modern context menu sparse AppX extension (best-effort; requires Developer Mode when unsigned)
    nsExec::ExecToLog 'powershell -NoProfile -ExecutionPolicy Bypass -Command "try { Get-AppxPackage -Name ThomasRohde.VMD.ShellExtension -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue; Add-AppxPackage -Register \"$INSTDIR\AppxManifest.xml\" -ExternalLocation \"$INSTDIR\" -ErrorAction Stop } catch { }"'

    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

Section "Add VMD CLI to User PATH (enables 'vmd' in terminal & for AI agents)" SecPath
    nsExec::ExecToLog 'powershell -NoProfile -ExecutionPolicy Bypass -Command "$$p = [Environment]::GetEnvironmentVariable(\"Path\", \"User\"); $$d = \"$INSTDIR\bin\"; $$parts = @($$p -split \";\" | Where-Object { $$_ }); if (-not ($$parts | Where-Object { $$_.TrimEnd(\"\\\") -ieq $$d.TrimEnd(\"\\\") })) { [Environment]::SetEnvironmentVariable(\"Path\", (($$parts + $$d) -join \";\"), \"User\") }"'
SectionEnd

Section "Start Menu Shortcut" SecStartMenu
    CreateDirectory "$SMPROGRAMS\${APP_NAME}"
    CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\vmd.ico" 0
    CreateShortcut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\vmd.ico" 0
SectionEnd

Section /o "Desktop Shortcut" SecDesktop
    CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\vmd.ico" 0
SectionEnd

; Component descriptions
!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} "Installs VMD executable, bundled showcase document, and uninstaller."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecAssoc} "Registers VMD as handler for .md, .markdown, .mdown, .mkd, and .mdx files."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecContextMenu} "Adds Open in VMD to Windows Explorer right-click menus for folders, folder backgrounds, drives, and files."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecPath} "Adds VMD to your user PATH so you can launch vmd from any terminal."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecStartMenu} "Creates shortcuts in the Windows Start Menu."
    !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Creates a shortcut on the Desktop."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; ============================================================================
; Uninstaller
; ============================================================================

Section "Uninstall"
    ; Close any running VMD instance (including minimized-to-tray) before removing files
    DetailPrint "Closing running VMD instances..."
    nsExec::Exec '"$SYSDIR\taskkill.exe" /IM ${APP_EXE} /T'
    Pop $0
    Sleep 500
    nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM ${APP_EXE} /T'
    Pop $0
    Sleep 300

    ; Remove shortcuts
    Delete "$DESKTOP\${APP_NAME}.lnk"
    RMDir /r "$SMPROGRAMS\${APP_NAME}"

    ; Remove files
    Delete "$INSTDIR\${APP_EXE}"
    Delete "$INSTDIR\vmd.ico"
    Delete "$INSTDIR\vmd_150.png"
    Delete "$INSTDIR\vmd_44.png"
    Delete "$INSTDIR\vmd_explorer_command.dll"
    Delete "$INSTDIR\AppxManifest.xml"
    Delete "$INSTDIR\README.md"
    Delete "$INSTDIR\bin\${APP_EXE}"
    RMDir "$INSTDIR\bin"
    Delete "$INSTDIR\examples\showcase.md"
    RMDir "$INSTDIR\examples"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"

    ; Remove file associations
    !insertmacro UnregisterMarkdownExt ".md"
    !insertmacro UnregisterMarkdownExt ".markdown"
    !insertmacro UnregisterMarkdownExt ".mdown"
    !insertmacro UnregisterMarkdownExt ".mkd"
    !insertmacro UnregisterMarkdownExt ".mdx"

    ; Remove context menu entries
    DeleteRegKey HKCU "Software\Classes\*\shell\OpenWithVMD"
    DeleteRegKey HKCU "Software\Classes\Directory\shell\OpenWithVMD"
    DeleteRegKey HKCU "Software\Classes\Directory\Background\shell\OpenWithVMD"
    DeleteRegKey HKCU "Software\Classes\Drive\shell\OpenWithVMD"
    nsExec::ExecToLog 'powershell -NoProfile -ExecutionPolicy Bypass -Command "Get-AppxPackage -Name ThomasRohde.VMD.ShellExtension -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue"'

    ; Remove ProgID, App Paths, Capabilities, Uninstall key
    DeleteRegKey HKCU "Software\Classes\${PROG_ID}"
    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\App Paths\${APP_EXE}"
    DeleteRegValue HKCU "Software\RegisteredApplications" "${APP_NAME}"
    DeleteRegKey HKCU "Software\${APP_NAME}"
    DeleteRegKey HKCU "${UNINST_KEY}"

    ; Remove from user PATH
    nsExec::ExecToLog 'powershell -NoProfile -ExecutionPolicy Bypass -Command "$$p = [Environment]::GetEnvironmentVariable(\"Path\", \"User\"); $$d1 = \"$INSTDIR\bin\"; $$d2 = \"$INSTDIR\"; if ($$p) { $$kept = ($$p -split \";\") | Where-Object { $$_ -and ($$_.TrimEnd(\"\\\") -ine $$d1.TrimEnd(\"\\\")) -and ($$_.TrimEnd(\"\\\") -ine $$d2.TrimEnd(\"\\\")) }; [Environment]::SetEnvironmentVariable(\"Path\", ($$kept -join \";\"), \"User\") }"'

    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
