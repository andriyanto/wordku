# WordKu in the Microsoft Store

`package.ps1` puts the programs of a portable zip into an MSIX for the Store. The Store signs the
package itself, so no certificate is needed. The MSI and the portable zip are not affected.

| File | What it is |
|---|---|
| `AppxManifest.xml.in` | The package manifest. Its identity is the one Partner Center assigned (Product identity); a test in `apps/wordcraft/src/store.rs` keeps it, and the file types, as they must be |
| `package.ps1` | Makes `wordku-<version>-windows-<arch>-store.msix` (needs the Windows SDK) |
| `Assets/`, `icons.sh` | The logos, drawn from `assets/app-icon` |

## Making the packages

Once per architecture, with the portable zips of the same version:

```powershell
pwsh packaging/msix/package.ps1 -Portable wordku-2.1.0-windows-x64-portable.zip
pwsh packaging/msix/package.ps1 -Portable wordku-2.1.0-windows-arm64-portable.zip
```

Upload both files to one submission. The programs must be newer than 2.0.1: up to that version
WordKu offers the releases on GitHub also in a Store package.

## Trying one before it is submitted

With Developer Mode on (Settings › System › For developers), register the folder the script made:

```powershell
Add-AppxPackage -Register target\msix-package\arm64\AppxManifest.xml
Get-AppxPackage AndriYanto.WordKu | Remove-AppxPackage   # to remove it
```

It then runs as a packaged app, but from that folder. An installed package is in `WindowsApps`,
which Windows protects, so what depends on that is only seen in a signed package: one signed with
a test certificate whose subject is the manifest's `Publisher`, or a submission to a private audience.

To check, none of it tried yet:

- The AI Agent. WordKu starts Claude Code, which starts `wordku-cli.exe` from the package's folder.
- Settings, the control key, personal templates and cover pages. Windows may keep what a packaged app writes
  under `%APPDATA%` in a folder of the package's own.
- Opening a file from Explorer, printing, and File › Options › Make WordKu the default.
- Help › Check for Updates and Download Latest open the Store page.

## Submitting

- `runFullTrust` needs a reason: WordKu is a Win32 desktop program, not a sandboxed one.
- The Store asks for a privacy policy; the AI Agent sends what the user asks about to Claude.
- Say that the app uses live generative AI, in Partner Center and in the description (policy
  11.16). The AI Agent pane has Report an Answer… for the same policy.
- The Store's copy has no Dukungan page: policy 10.8.2 takes donations only through a payment API.
