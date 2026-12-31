![Vizamba on the computer. Your music. Your server. Your look.](screenshots/hero.jpg)

<p align="center">
  <b>Vizamba</b> is a music player for your own music server and your own files, on your computer and your phone.<br>
  Free and open source. No account, no tracking.
</p>

<p align="center">
  <a href="../../releases/latest"><img alt="Download for Linux" src="https://img.shields.io/badge/Download_for_Linux-AppImage-FF7A1A?style=for-the-badge&labelColor=111111"></a>
  &nbsp;
  <a href="../../releases/latest"><img alt="Download for Windows" src="https://img.shields.io/badge/Download_for_Windows-Installer-FF7A1A?style=for-the-badge&labelColor=111111"></a>
  &nbsp;
  <a href="../../releases/download/android/Vizamba-for-Android.apk"><img alt="Download for Android" src="https://img.shields.io/badge/Download_for_Android-APK-FF7A1A?style=for-the-badge&labelColor=111111"></a>
</p>

Made for [Navidrome](https://www.navidrome.org) and other OpenSubsonic servers (tried with Navidrome), and it also
plays your own files with no server at all.

## Arrange it your way

![The window's widgets, shown pulled apart: navigation, queue, page, lyrics, visualizer, equalizer, party and player bar.](screenshots/layout.jpg)

On the computer the window is made of widgets: navigation, page, queue, lyrics, player bar, visualizer, equalizer and
party. Press the pencil on Home, then drag them where you want them, resize them, stack two side panels in one column or
take out what you don't need.

## Lyrics you can sing and search

![Full screen lyrics with karaoke and the queue beside them.](screenshots/lyrics.jpg)

Synced lyrics follow the song, and a click on a line jumps there. With **karaoke** on, the line being sung fills with
colour, word by word when the lyrics carry word times. Lyrics your server doesn't have can come from
[LRCLIB](https://lrclib.net) once you switch it on. Search looks inside lyrics too, so a line you remember is enough to
find the song.

## Make it look like yours

![The same album page in all nine themes, some shown dark and some light.](screenshots/themes.jpg)

Nine themes, each dark and light, with their own colours, fonts and corners, and a studio to make your own. The accent
follows the cover of what is playing, or stays with the theme if you prefer.

## Listen together

![A party of four: the DJ's queue, the lyrics and who is listening. Needs Vizamba Activity.](screenshots/party.jpg)

**Listening together needs Vizamba Activity**, a free service that you (or whoever runs your server) set up beside a
Navidrome server. Other Subsonic servers are meant to work too, but I have only tried Navidrome. Without it there are
no parties, and it does not work with Jellyfin. Get it from
[its repository](https://github.com/soleKepler/vizamba-activity), where the program is still called by its earlier
name, `soundera-activity`.

With it, start a party of up to five people. One is the DJ and everyone hears what they play. Listeners can suggest
songs, and the DJ decides who may add to the queue. The same service lets you follow people, see what they are playing
and react to it.

## On your phone

<p align="center">
  <img width="24%" alt="Lyrics that move with you: the line being sung lights up." src="screenshots/phone-lyrics.jpg">
  <img width="24%" alt="Find it by one line: search looks inside your lyrics." src="screenshots/phone-search.jpg">
  <img width="24%" alt="Take it offline: keep an album or a playlist on your phone." src="screenshots/phone-offline.jpg">
  <img width="24%" alt="Listen together: one person picks the music. Needs Vizamba Activity on your server." src="screenshots/phone-together.jpg">
</p>

## Offline on computer and phone

Keep a song, an album or a playlist and it plays without the server. Point Vizamba at a folder of your own music and
those files sit in the same library, server or no server.

## And the rest

**Computer and phone**

- Gapless playback, crossfade, ReplayGain, a ten-band equalizer and a visualizer.
- Radio from a song or artist, your server's internet radio stations and share links, where your server offers them.
- Moving the music between your own devices (needs Vizamba Activity).

**Computer only**

- Volume boost, equalizer profiles, star ratings, things you never want suggested, and a smart playlist editor
  (Navidrome).
- Its own title bar with keep on top, tray and media keys, zoom, and shortcuts you can change.
- Casting to UPnP and Google Cast speakers. This is new and has been tested only against stand-ins, not real speakers.
- English, Türkçe, Español, Deutsch, Français, Português, Русский, العربية, 中文, 日本語 and हिन्दी.

**Phone**

- Android 10 or newer, home-screen widgets, and sign in by scanning a code from your computer.
- Android Auto. The app is not from the Play Store, so first switch on **Unknown sources** in Android Auto's developer
  settings.
- English, Türkçe and Español.

**Jellyfin**

Jellyfin support is included but has not been tried against a real Jellyfin server yet. With Jellyfin there are no
ratings, radio, share links, smart playlists, parties or moving music between devices.

## Download

| System | File | How |
|---|---|---|
| Linux (x86_64) | `Vizamba-<version>-x86_64.AppImage` | Make it executable (`chmod +x Vizamba-*.AppImage`) and run it. Without FUSE, add `--appimage-extract-and-run`. |
| Linux (x86_64) | `Vizamba-<version>-linux-x86_64.tar.gz` | Unpack it and run `install.sh` (for your user) or `install.sh --system`. `uninstall.sh` removes it. |
| Windows 10 or 11 (64-bit) | `Vizamba-<version>-Setup.exe` | Run the installer. It needs no administrator rights. |
| Android 10 or newer | [`Vizamba-for-Android.apk`](../../releases/download/android/Vizamba-for-Android.apk) | Open the file on your phone and allow your browser to install it. The app then offers its own updates. |

Computer files are on the [latest release](../../releases/latest) page.

**Windows:** the installer is not signed with a paid certificate, so Windows may say it protected your PC. Press
**More info**, then **Run anyway**. The Windows version has had less testing than the Linux one.

## First start

Open Vizamba and enter your server's address, user name and password, or choose a folder of music instead. That is the
whole setup. An address that starts with `http://` is not encrypted, so use it only on your own network.

No server to hand? Try it with Navidrome's public demo: address `https://demo.navidrome.org`, user `demo`, password
`demo`.

## Quiet by default

- The app talks to your server. It also asks GitHub whether there is a new version, when it starts on the computer and
  once a day on Android.
- Lyrics from LRCLIB, biographies from Wikipedia, artist pictures from TheAudioDB and casting are each off until you
  switch them on, and each switch says what is sent.
- Your password is kept in the system keyring (Secret Service, KDE Wallet or Windows Credential Manager) or your
  phone's encrypted storage, never in a settings file.
- Updates are signed with [minisign](https://jedisct1.github.io/minisign/) and installed only when the signature is
  valid. The public key is in [SECURITY.md](SECURITY.md).

Found a weakness? Please read the [security policy](SECURITY.md) and report it privately.

## Build it yourself

On Debian or Ubuntu, with a current stable Rust:

```bash
sudo apt-get install -y pkg-config libasound2-dev libxkbcommon-dev libwayland-dev libdbus-1-dev
```

```bash
cargo build --release -p vizamba-app
```

To try it against a made-up library without touching your settings, run `scripts/demo.sh`. The Android app needs
JDK 21, Android SDK platform 35, NDK 27.2.12479018, the Rust Android targets and `cargo-ndk`:

```bash
cd android && ./gradlew assembleDebug
```

## Who makes it

Vizamba is made by one person, under the name [Studio soleKepler](https://solekepler.com). It is an independent
project, not affiliated with or endorsed by Navidrome, Jellyfin or LRCLIB. Bugs go to GitHub Issues. I read them when
I can and cannot promise a reply.

**AI disclosure:** most of Vizamba's code was written with an AI coding assistant (Claude). I decide what it does and
how it looks, and I maintain it.

## Licence

Copyright (c) 2026 ennuiLife. Vizamba is free software under the [GPL-3.0](LICENSE). Fonts and artwork keep their
licences beside their files; notes on third-party code are in [THIRD_PARTY.md](THIRD_PARTY.md).

*The pictures on this page are Vizamba itself, running against a made-up demo library: the artists, albums, people and
lyrics are invented and the audio is generated. The cover and profile pictures are public-domain artworks from
[The Met's Open Access collection](https://www.metmuseum.org/about-the-met/policies-and-documents/open-access).*
