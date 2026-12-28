# TabPilot

**English** · [Українська](README.uk.md) · [Português (Portugal)](README.pt-PT.md) · [Русский](README.ru.md)

Send a link from your phone to Brave or Chrome on your Windows PC. Use the phone as a remote while the video plays on the computer. All you need on the phone is a browser.

**[Download TabPilot.exe](https://github.com/BrainMcLore/tabpilot/releases/latest/download/TabPilot.exe)** · Windows x64 · [SHA-256](https://github.com/BrainMcLore/tabpilot/releases/latest/download/SHA256SUMS.txt)

<img align="right" width="270" src="docs/remote-en.png" alt="TabPilot · English">

## Get connected

1. Run `TabPilot.exe` on your PC. Keep the console window open and choose Brave or Chrome on the pairing page.
2. Connect your phone to the same Wi-Fi and scan the QR code. You can also type the address and six-digit code shown on the PC.
3. Paste a link, tap **Open**, then press play.

Use the globe in the header to change languages. English is the default. Each device remembers its own choice.

## While watching

- Jump 10 seconds, tap the timeline, and adjust volume or speed.
- **Full screen** expands the player on the PC. Tap again to leave full screen.
- **Quality** and **Audio track** list options exposed by the video player or page. A check mark shows the current setting when the site reports it. If an option is missing, use **Tab preview** to open the site’s own menu.
- **Skip ad** lights up when TabPilot finds an available skip button. It only clicks on request. The site controls when ads can be skipped.
- Open **Tab preview** to click on the page, scroll or type into a selected field. Use the tabs button to switch or close tabs.

After switching audio tracks, tap **Quality** again. TabPilot can open the player’s settings and read a nested quality menu. If the list is incomplete, open **Tab preview**, tap **Zoom in** and then the player’s gear icon. Tap **Quality** below the image to scan again, or pick a resolution directly on the image.

<br clear="right">

## Automatic updates

If you have 1.0.0, download the new EXE once and replace the old one with TabPilot closed. From 1.1.0, TabPilot checks GitHub Releases at startup and every six hours. It downloads newer stable builds, checks the SHA-256 against both GitHub’s asset digest and `SHA256SUMS.txt`, and replaces the EXE in the same folder. Keep the app in a writable folder. The previous copy stays beside it with a `.tabpilot-previous` suffix.

You can finish watching before restarting. Choose **Restart** on the PC or open TabPilot again later. Restarting closes the viewing window and requires pairing again. To disable checks, close TabPilot and add `updates=off` to `%LOCALAPPDATA%\TabPilot\settings.txt` (create the file if needed).

## Before you share a code

Anyone with the code or QR link can view and control tabs in the separate TabPilot browser profile. Use a trusted home network. Local HTTP traffic is unencrypted, including keystrokes and previews. Avoid entering passwords through the remote. Keep port 8787 off the public internet.

**Change code and disconnect remotes** revokes the existing pairing key. **Stop** closes the viewing window and server. Launching the EXE again while it is running reopens the pairing page. The profile keeps its cookies and history under `%LOCALAPPDATA%\TabPilot`.

## Troubleshooting

- Windows may warn about the unsigned executable. If the phone cannot connect, check Windows Firewall and make sure both devices are on the same subnet. Guest Wi-Fi often isolates devices.
- The remote looks for HTML5 players, including players in embedded frames. If a site requires a first click, tap the video in the preview. Protected media, live streams and custom players may restrict capture, seeking or full screen.
- Tested with Brave and Chrome for Testing on Windows using a local video page, a two-resolution HLS stream with two audio tracks, and an emulated phone viewport. Physical phones and individual streaming sites have not been verified.

## Build and test

Install Rust with the Windows x64 MSVC toolchain and Windows SDK. Run `./Build-Release.ps1` in PowerShell to produce the EXE, ZIP and SHA-256 checksums in `dist`.

```powershell
cargo build --release --locked
cargo test --release --locked
cargo clippy --release --all-targets -- -D warnings
node tests/locales.mjs
```

The browser test uses Node.js 22+, FFmpeg and at least one supported browser. It opens temporary profiles under `target` and uses loopback port 18787.

```powershell
ffmpeg -f lavfi -i "testsrc2=duration=120:size=320x180:rate=5" -an -c:v libvpx -speed 8 -b:v 100k -y target/test.webm
node tests/browser.mjs
```

Optional environment variables include `TABPILOT_IP` for the PC’s private IPv4 address, `TABPILOT_PORT` for the listening port, `TABPILOT_BRAVE` and `TABPILOT_CHROME` for browser executable paths, and `TABPILOT_DATA` for the profile directory.

## Credits

The bundled [Manrope font](web/LICENSE-Manrope.txt) and [Lucide icons](web/LICENSE-Lucide.txt) are served locally. Their licenses are also included at `/licenses` on the running server. Interface design informed by [Unslop](https://github.com/heydamir/unslop) by Damir Sokolovsky (CC BY 4.0).
