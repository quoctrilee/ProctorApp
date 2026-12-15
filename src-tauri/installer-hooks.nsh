!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "Software\Classes\proctor" "" "URL:ProctorApp"
  WriteRegStr HKCU "Software\Classes\proctor" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\proctor\shell\open\command" "" '$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\"'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ReadRegStr $0 HKCU "Software\Classes\proctor\shell\open\command" ""
  StrCmp $0 '$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\"' 0 +2
  DeleteRegKey HKCU "Software\Classes\proctor"
!macroend
