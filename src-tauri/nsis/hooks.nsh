; Per-user file associations for APK Installer RS (ASCII only so makensis
; does not depend on a BOM). The app can also register / remove these from
; Settings -> File associations at runtime.

!macro NSIS_HOOK_POSTINSTALL
  ; ProgID + open command
  WriteRegStr HKCU "Software\Classes\APKInstallerRS" "" "APK Package"
  WriteRegStr HKCU "Software\Classes\APKInstallerRS" "FriendlyTypeName" "APK Package"
  WriteRegStr HKCU "Software\Classes\APKInstallerRS\DefaultIcon" "" '"$INSTDIR\apk-installer-rs.exe",0'
  WriteRegStr HKCU "Software\Classes\APKInstallerRS\shell\open\command" "" '"$INSTDIR\apk-installer-rs.exe" "%1"'
  ; Default apps capability registration
  WriteRegStr HKCU "Software\Classes\APKInstallerRS\Capabilities" "ApplicationName" "APK Installer RS"
  WriteRegStr HKCU "Software\Classes\APKInstallerRS\Capabilities" "ApplicationDescription" "Open APK packages and install them to Android devices over ADB"
  WriteRegStr HKCU "Software\Classes\APKInstallerRS\Capabilities" "ApplicationIcon" '"$INSTDIR\apk-installer-rs.exe",0'
  WriteRegStr HKCU "Software\Classes\APKInstallerRS\Capabilities\FileAssociations" ".apk" "APKInstallerRS"
  WriteRegStr HKCU "Software\Classes\APKInstallerRS\Capabilities\FileAssociations" ".apk.1" "APKInstallerRS"
  WriteRegStr HKCU "Software\Classes\APKInstallerRS\Capabilities\FileAssociations" ".apk.1s" "APKInstallerRS"
  WriteRegStr HKCU "Software\Classes\APKInstallerRS\Capabilities\FileAssociations" ".apks" "APKInstallerRS"
  WriteRegStr HKCU "Software\Classes\APKInstallerRS\Capabilities\FileAssociations" ".xapk" "APKInstallerRS"
  WriteRegStr HKCU "Software\Classes\APKInstallerRS\Capabilities\FileAssociations" ".apkm" "APKInstallerRS"
  WriteRegStr HKCU "Software\RegisteredApplications" "APKInstallerRS" "Software\Classes\APKInstallerRS\Capabilities"
  ; "Open with" application entry
  WriteRegStr HKCU "Software\Classes\Applications\apk-installer-rs.exe" "FriendlyAppName" "APK Installer RS"
  WriteRegStr HKCU "Software\Classes\Applications\apk-installer-rs.exe\DefaultIcon" "" '"$INSTDIR\apk-installer-rs.exe",0'
  WriteRegStr HKCU "Software\Classes\Applications\apk-installer-rs.exe\shell\open\command" "" '"$INSTDIR\apk-installer-rs.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\Applications\apk-installer-rs.exe\SupportedTypes" ".apk" ""
  WriteRegStr HKCU "Software\Classes\Applications\apk-installer-rs.exe\SupportedTypes" ".apk.1" ""
  WriteRegStr HKCU "Software\Classes\Applications\apk-installer-rs.exe\SupportedTypes" ".apk.1s" ""
  WriteRegStr HKCU "Software\Classes\Applications\apk-installer-rs.exe\SupportedTypes" ".apks" ""
  WriteRegStr HKCU "Software\Classes\Applications\apk-installer-rs.exe\SupportedTypes" ".xapk" ""
  WriteRegStr HKCU "Software\Classes\Applications\apk-installer-rs.exe\SupportedTypes" ".apkm" ""
  ; Per-user extension registration (Windows UserChoice still takes precedence if set)
  WriteRegStr HKCU "Software\Classes\.apk\OpenWithProgids" "APKInstallerRS" ""
  WriteRegStr HKCU "Software\Classes\.apk.1\OpenWithProgids" "APKInstallerRS" ""
  WriteRegStr HKCU "Software\Classes\.apk.1s\OpenWithProgids" "APKInstallerRS" ""
  WriteRegStr HKCU "Software\Classes\.apks\OpenWithProgids" "APKInstallerRS" ""
  WriteRegStr HKCU "Software\Classes\.xapk\OpenWithProgids" "APKInstallerRS" ""
  WriteRegStr HKCU "Software\Classes\.apkm\OpenWithProgids" "APKInstallerRS" ""
  WriteRegStr HKCU "Software\Classes\.apk" "" "APKInstallerRS"
  WriteRegStr HKCU "Software\Classes\.apk.1" "" "APKInstallerRS"
  WriteRegStr HKCU "Software\Classes\.apk.1s" "" "APKInstallerRS"
  WriteRegStr HKCU "Software\Classes\.apks" "" "APKInstallerRS"
  WriteRegStr HKCU "Software\Classes\.xapk" "" "APKInstallerRS"
  WriteRegStr HKCU "Software\Classes\.apkm" "" "APKInstallerRS"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x0000, p 0, p 0)'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegValue HKCU "Software\RegisteredApplications" "APKInstallerRS"
  DeleteRegKey HKCU "Software\Classes\APKInstallerRS"
  DeleteRegKey HKCU "Software\Classes\Applications\apk-installer-rs.exe"
  DeleteRegValue HKCU "Software\Classes\.apk\OpenWithProgids" "APKInstallerRS"
  DeleteRegValue HKCU "Software\Classes\.apk.1\OpenWithProgids" "APKInstallerRS"
  DeleteRegValue HKCU "Software\Classes\.apk.1s\OpenWithProgids" "APKInstallerRS"
  DeleteRegValue HKCU "Software\Classes\.apks\OpenWithProgids" "APKInstallerRS"
  DeleteRegValue HKCU "Software\Classes\.xapk\OpenWithProgids" "APKInstallerRS"
  DeleteRegValue HKCU "Software\Classes\.apkm\OpenWithProgids" "APKInstallerRS"
  ReadRegStr $0 HKCU "Software\Classes\.apk" ""
  StrCmp $0 "APKInstallerRS" 0 +2
    DeleteRegValue HKCU "Software\Classes\.apk" ""
  ReadRegStr $0 HKCU "Software\Classes\.apk.1" ""
  StrCmp $0 "APKInstallerRS" 0 +2
    DeleteRegValue HKCU "Software\Classes\.apk.1" ""
  ReadRegStr $0 HKCU "Software\Classes\.apk.1s" ""
  StrCmp $0 "APKInstallerRS" 0 +2
    DeleteRegValue HKCU "Software\Classes\.apk.1s" ""
  ReadRegStr $0 HKCU "Software\Classes\.apks" ""
  StrCmp $0 "APKInstallerRS" 0 +2
    DeleteRegValue HKCU "Software\Classes\.apks" ""
  ReadRegStr $0 HKCU "Software\Classes\.xapk" ""
  StrCmp $0 "APKInstallerRS" 0 +2
    DeleteRegValue HKCU "Software\Classes\.xapk" ""
  ReadRegStr $0 HKCU "Software\Classes\.apkm" ""
  StrCmp $0 "APKInstallerRS" 0 +2
    DeleteRegValue HKCU "Software\Classes\.apkm" ""
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x0000, p 0, p 0)'
!macroend
