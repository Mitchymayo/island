Download `island.exe` and run it. There is no installer.

**The first time, Windows may say "Windows protected your PC".** It says that about any new app that is not signed. Choose **More info**, then **Run anyway**. It asks once.

**If there is no "Run anyway" button,** Smart App Control is on, and it blocks unsigned apps it does not know. Island will not run there. Please don't turn Smart App Control off just for this.

A small dark bar then sits at the top centre of your main screen. Rest the pointer on it and the panel drops down. Quit and Start with Windows are in the tray icon's menu.

To check the download, compare it with `island.exe.sha256`:

```
Get-FileHash island.exe
```

Or ask GitHub which commit it was built from: `gh attestation verify island.exe --repo Mitchymayo/island`
