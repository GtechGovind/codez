# Install

On a Mac or on Linux, one line does it:

```bash
curl -fsSL https://raw.githubusercontent.com/GtechGovind/codez/main/scripts/install.sh | bash
```

It puts Codez in `/Applications` on a Mac and in `~/.local` on Linux. Set `CODEZ_INSTALL_DIR` to choose another
folder.

Or get the installer for your system from the [latest release](https://github.com/GtechGovind/codez/releases/latest).

| System | File | Needs |
|---|---|---|
| macOS | `Codez-…-macos-arm64.dmg` | macOS 12 or newer, Apple silicon |
| Windows | `Codez-…-windows-x86_64-Setup.exe` | [Git for Windows](https://git-scm.com/download/win) |
| Debian, Ubuntu | `Codez-…-linux-x86_64.deb` | Ubuntu 24.04, Debian 13 or newer, Vulkan |
| Other Linux | `Codez-…-linux-x86_64.tar.gz` | glibc 2.35 or newer, a current Vulkan driver |

`SHA256SUMS.txt` in the release has the checksum of each file.

## macOS

1. Open the `.dmg` and drag Codez to Applications.
2. Open Codez once. Then open **System Settings → Privacy & Security** and choose **Open Anyway**.
3. When you send the first message, macOS asks whether Codez may use your key. Choose **Always Allow**.

## Windows

1. Install [Git for Windows](https://git-scm.com/download/win) if you do not have it. Codez uses its `bash`.
2. Run the `Setup.exe`. Choose **More info**, then **Run anyway**.

## Linux

On Debian or Ubuntu:

```bash
sudo apt install ./Codez-*-linux-x86_64.deb
```

On other systems, unpack the `.tar.gz` and run `codez` from it.

## Next

Start Codez and follow [Getting started](Getting-Started).
