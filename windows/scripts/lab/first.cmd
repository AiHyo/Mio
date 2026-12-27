@echo off
rem First logon in the test machine: start the helper with every logon, keep the desktop awake and quiet.
mkdir C:\mio 2>nul
copy /y %1\mio-lab.exe C:\mio\ >nul
reg add HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v MioLab /d C:\mio\mio-lab.exe /f
powercfg /change monitor-timeout-ac 0
powercfg /change standby-timeout-ac 0
powercfg /hibernate off
reg add "HKCU\Control Panel\Desktop" /v ScreenSaveActive /d 0 /f
reg add HKLM\SOFTWARE\Policies\Microsoft\Windows\Personalization /v NoLockScreen /t REG_DWORD /d 1 /f
reg add HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU /v NoAutoUpdate /t REG_DWORD /d 1 /f
reg add HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent /v DisableWindowsConsumerFeatures /t REG_DWORD /d 1 /f
reg add HKCU\Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement /v ScoobeSystemSettingEnabled /t REG_DWORD /d 0 /f
reg add HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager /v SubscribedContent-338389Enabled /t REG_DWORD /d 0 /f
reg delete HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v OneDriveSetup /f 2>nul
schtasks /create /tn MioLabAdmin /tr "C:\mio\mio-lab.exe" /sc onlogon /rl highest /f >nul
schtasks /change /tn MioLabAdmin /disable >nul
start "" C:\mio\mio-lab.exe
