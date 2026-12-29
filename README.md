# SeerrCtrl for Linux phones

[![Tests](https://github.com/VoidedKN0X/SeerrCtrl-Linux/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/VoidedKN0X/SeerrCtrl-Linux/actions/workflows/ci.yml) [![Latest release](https://img.shields.io/github/v/release/VoidedKN0X/SeerrCtrl-Linux?label=release)](https://github.com/VoidedKN0X/SeerrCtrl-Linux/releases/latest) [![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)

A native GTK4/libadwaita version of [SeerrCtrl](https://github.com/VoidedKN0X/SeerrCtrl), the app
for [Seerr](https://github.com/seerr-team/seerr) (and the older Jellyseerr and Overseerr), for
Linux phones (postmarketOS/Alpine, Phosh). Discover, request and manage movies and series on your
self-hosted server, with everything the web UI can do. Written in Rust against Seerr's REST API,
with the Ctrl series look of the Android app. No Android runtime, no emulation, no web view.

Part of the Ctrl series by VKNXWorks.

## Screenshots

<p><img src="data/screenshots/1-discover.png" width="200" alt="Discover and request movies and series"> <img src="data/screenshots/2-requests.png" width="200" alt="Requests to approve"> <img src="data/screenshots/3-issues.png" width="200" alt="Issues"></p>

## Features

- **Sign in** with Jellyfin/Emby (including Quick Connect), Plex (on plex.tv in your browser) or a
  Seerr account, to any server address. A self-signed certificate is trusted only after you confirm
  its SHA-256 fingerprint, and plain http only after a "Not encrypted" warning.
- **Discover** with the server's own sliders in its order (recently added, recent requests, your
  watchlist, trending, popular, upcoming, genres, studios, networks, and custom keyword, genre,
  search, studio, network and streaming sliders), and a hero card with requests waiting for you.
  The page is kept on the phone, so it shows at once and the fresh one follows. Pull down to refresh.
- **Search** for titles and people, keywords and studios, with shortcuts to browse movies, series,
  trending and upcoming. Every list has **See all** with the web UI's **filters**: sort, genres,
  release years, original language, runtime, TMDB rating, minimum votes and streaming services.
- **Title pages** with backdrop, status, ratings (TMDB, Rotten Tomatoes critics and audience, IMDb),
  facts, where to stream in your region, seasons with their episodes, the collection, cast and crew,
  creators, issues, keywords, recommendations and similar titles, the trailer, and **Play on** your
  media server (also in 4K).
- **Request** movies and series, in 4K too, with season picking, your quota, and the advanced
  options: server, quality profile, root folder, language profile, tags and "request as".
- **Collections**: request every movie of a collection you don't have yet in one go (in 4K too),
  or blocklist the collection.
- **Requests list** with status, type and "recently changed" filters: **swipe right to approve,
  left to decline**, or **Select several** and approve or decline them together. Edit, retry,
  cancel or delete requests.
- **Watchlist**: add and remove titles, see yours and (with permission) other people's.
- **Upcoming calendar** for your requests, everyone's or your watchlist: cinema, digital and disc
  releases and new episodes on a month grid; **Add to calendar** opens the event in your calendar app.
- **Issues**: report (with season and episode), comment, edit and delete comments, resolve, reopen
  and delete.
- **Profiles** with requests, quotas and stats; **account settings** for name, email, Discord ID,
  regions, language, quotas, Plex watchlist sync, password, notification preferences per agent
  (email, Discord with user IDs, Pushbullet, Pushover, Telegram, web push) and permissions.
- **Full admin**: users (search, sort, create, import from Jellyfin/Emby/Plex, delete, permissions
  for several at once), the blocklist, and every server setting: general (with API key
  regeneration), sign-in methods, default permissions and quotas, network, the media server
  connection, libraries and full scans, Radarr/Sonarr servers (test, profiles, folders, tags),
  metadata providers, Tautulli, override rules, all notification agents with test, discover
  sliders (order, switch, add, delete, reset), jobs (run, cancel, reschedule), caches (flush),
  logs (by level, search) and about.
- **Manage a title**: mark available, partially available or not available, open in or remove from
  Radarr/Sonarr (also 4K), clear its data, blocklist it.
- **Notifications** when your requests are approved, declined, failed or available and when your
  issues get replies or fixes; managers also get new requests with **Approve/Decline** buttons, and
  new issues. Checked every 15, 30 or 60 minutes, with **Check now**. SeerrCtrl keeps running in the
  background for this (started at login) while notifications are on. With
  [NtfyCtrl](https://github.com/VoidedKN0X/NtfyCtrl-Linux) installed and switched on, SeerrCtrl doesn't
  keep running for this: NtfyCtrl's small service wakes it for each push or check.
- **Instant notifications with ntfy**: SeerrCtrl subscribes to its own unguessable topic on ntfy.sh
  or your own ntfy server; Seerr's webhook posts to it, set up for you or by hand (address and
  payload with copy buttons), with a test push. Background checks keep running as the fallback.
  A push carries no titles or names: SeerrCtrl asks your server itself.
- **Open in ArrCtrl** from movie and series pages, when an app handles `arrctrl:` links.
- **Links**: `seerrctrl://movie/<tmdb id>` and `seerrctrl://tv/<tmdb id>` open a title (for the other
  Ctrl apps); a themoviedb.org or imdb.com link passed to SeerrCtrl (`seerrctrl <link>`) or typed or
  pasted in Search opens that title, ready to request.
- **App lock** with its own PIN of 6 to 12 digits (obvious ones refused) and optional fingerprint
  unlock through fprintd. The PIN is stretched with 600,000 rounds of PBKDF2 and mixed with a secret
  in the keyring; your sign-in is kept in the keyring and, with notifications off, also sealed with
  the PIN while the app is locked. Wrong PINs wait 30 seconds after 5 tries, doubling up to 15
  minutes; the PIN is needed after a restart and every 72 hours. Lock again straight away, after
  1, 5 or 15 minutes or 1 hour away, or only when the app restarts, and always when the phone locks
  its screen or goes to sleep. The lock stays on when its file is deleted, and the wait after wrong
  PINs can't be reset that way. "Forgot PIN?" logs out after you confirm with your phone's own
  password. With the lock on, notifications only say what kind
  of news it is, with no titles, names, posters or buttons.
- **Private by default**: profile pictures from Gravatar and Plex are off unless you turn them on,
  the session only ever goes to your own server (never across a redirect), and SeerrCtrl has no
  analytics, crash reporting or tracking. Signing out removes this account's cached details,
  pictures, saved Discover page and notification state from the phone.
- **Back up and restore settings** to a file: poster size, browsing and notification choices, never
  your server, sign-in, PIN or certificate.
- **Ctrl Tonal look**, as in SeerrCtrl for Android: every screen built from deep tones of one colour
  family (soft light ones in light mode), cards and settings lists as solid rounded blocks one tone
  above the background with icons in small tiles, the hero on Discover as a big number with no box,
  Android's back bar on every sub screen, and the floating pill tab bar (see-through in the bar tone;
  the selected tab on a soft accent pill with its name). Dark and light follow Phosh's dark-style
  setting or your choice (System, Light, Dark, Pure black). **Colour from wallpaper** (on by default)
  takes the tones from the phone's accent colour, otherwise from SeerrCtrl's sky blue; **Reduce
  transparency** makes the tab bar solid. System fonts only (the phone's monospace font for labels and
  figures). Poster size; tablet and landscape layout with the tabs in the header.
- **Short vibrations** when you switch tabs, flip a switch or type your PIN; a firmer one when you hold
  a user in the list to select several, and after a wrong PIN. They follow the phone's own feedback
  setting (feedbackd): on silent nothing vibrates. The app has no switch of its own for them.
- **A hidden easter egg**: tap the "Pending"/"Requested" button of a title that's already on its way
  three times.
- **In English, Dutch, French or German**, following your phone's language.

## Install on your phone (postmarketOS / Alpine, aarch64)

**With apk (recommended).** Add the [Ctrl apk repository](https://github.com/VoidedKN0X/ctrl-apk) to the phone once (three commands, in its README), then:

```sh
sudo apk add seerrctrl
```

It installs in `/usr` with everything it needs, and updates with the rest of the system (`sudo apk upgrade`, or GNOME Software's updates).

**Or by hand, from a release:**

Download `SeerrCtrl-Linux-<version>-aarch64-alpine.tar.gz` from the
[latest release](https://github.com/VoidedKN0X/SeerrCtrl-Linux/releases/latest), then on the phone:

```sh
sudo apk add gtk4.0 libadwaita gnome-keyring
tar xzf SeerrCtrl-Linux-*-aarch64-alpine.tar.gz && cd SeerrCtrl-Linux-*-aarch64-alpine
sh install.sh
```

It installs into your own `~/.local` (no root): the app, its icon and its app-grid entry.

## Built by GitHub

**Built by GitHub, not on a personal computer.** Releases are built by [GitHub Actions](.github/workflows/ci.yml)
from the code in this repository, natively on aarch64 in Alpine edge, after the tests pass; the job that
builds has no secrets and the job that publishes runs none of the app's code.

**Check a download.** Compare `sha256sum SeerrCtrl-Linux-<version>-aarch64-alpine.tar.gz` with the SHA-256 in
the release notes, and check where it was built with the [GitHub CLI](https://cli.github.com/):
`gh attestation verify SeerrCtrl-Linux-<version>-aarch64-alpine.tar.gz -R VoidedKN0X/SeerrCtrl-Linux --signer-workflow VoidedKN0X/ctrl-apk/.github/workflows/app-release.yml`
(the release workflow is shared by all Ctrl apps and lives in the Ctrl apk repository).

## Privacy

SeerrCtrl only talks to your own Seerr server, to TMDB (image.tmdb.org) for posters and photos when your
server doesn't keep them itself, to plex.tv while you sign in with Plex, and, if you turn on push, to
the ntfy server you choose. Profile pictures from Gravatar and Plex load only when you allow it. No
analytics, no crash reports. Your sign-in stays in the phone's keyring. **Run in the background**
(Settings › Notifications) decides whether SeerrCtrl keeps running after you close it: off, nothing of
SeerrCtrl runs or starts at login.

## Security

Found a security problem? Please don't open a public issue: [report it privately](https://github.com/VoidedKN0X/SeerrCtrl-Linux/security/advisories/new). [SECURITY.md](SECURITY.md) says what counts, which versions get fixes and how releases are built and protected.

## Not possible on Phosh

Hiding the app in screenshots and in the app
switcher (Phosh has no such feature for apps), hiding other apps' floating windows, the Android
battery-restriction setting and asking Android for notification permission (Linux has neither),
opening links in an in-app browser tab (no web view is used; links open in your browser), a share
sheet (Phosh has none: pass or paste the link instead), and requiring the phone to be unlocked for
Approve/Decline on a notification (Phosh doesn't offer that to apps; with the app lock on there are
no buttons at all). **Colour from wallpaper**: Phosh offers apps no wallpaper colours (Material You), so
SeerrCtrl works its tones out from the accent colour chosen in the phone's settings (libadwaita's
system accent) the same way Android does from its own colour. **The app icon**
is the Android one on its tile (with the dark-mode drawing): a desktop icon can't change with the
theme, and Phosh has no themed (monochrome) icons. **The theme choice** (System, Light, Dark, Pure
black) is kept from earlier versions: SeerrCtrl for Android simply follows the phone's light or dark
mode, which "System" (the default) does here.

## Development

Building from source and testing: [DEVELOPMENT.md](DEVELOPMENT.md).

## Support the project

SeerrCtrl is free and open source. If it's useful to you, you can support development on [GitHub Sponsors](https://github.com/sponsors/VoidedKN0X). Bugs and ideas are welcome in the [issue tracker](https://github.com/VoidedKN0X/SeerrCtrl-Linux/issues). Starring the repo helps too.

## The Ctrl series

Native apps for self-hosted services and everyday tools, all with the same design. Most of them exist for Android and for Linux phones (postmarketOS / Phosh). The Android apps install from their Releases page or the [CtrlF-Droid](https://github.com/VoidedKN0X/CtrlF-Droid) F-Droid repo, the Linux apps with apk from the [Ctrl apk repository](https://github.com/VoidedKN0X/ctrl-apk).

| App | What it's for | Android | Linux |
| --- | --- | --- | --- |
| AdCtrl | Control your AdGuard Home DNS server | [AdCtrl](https://github.com/VoidedKN0X/AdCtrl) | [AdCtrl-Linux](https://github.com/VoidedKN0X/AdCtrl-Linux) |
| ArrCtrl | Radarr, Sonarr, Prowlarr, Bazarr, qBittorrent, autobrr and Cleanuparr in one app | [ArrCtrl](https://github.com/VoidedKN0X/ArrCtrl) | [ArrCtrl-Linux](https://github.com/VoidedKN0X/ArrCtrl-Linux) |
| AskCtrl | Chat with Claude, OpenAI and your own AI servers, with your own keys | [AskCtrl](https://github.com/VoidedKN0X/AskCtrl) | [AskCtrl-Linux](https://github.com/VoidedKN0X/AskCtrl-Linux) |
| AuthCtrl | Offline two-factor authenticator with an encrypted vault | [AuthCtrl](https://github.com/VoidedKN0X/AuthCtrl) | [AuthCtrl-Linux](https://github.com/VoidedKN0X/AuthCtrl-Linux) |
| BeamCtrl | TV remote for phones with an IR blaster | [BeamCtrl](https://github.com/VoidedKN0X/BeamCtrl) | – |
| BinCtrl | Waste collection calendar for Belgium, with reminders | [BinCtrl](https://github.com/VoidedKN0X/BinCtrl) | [BinCtrl-Linux](https://github.com/VoidedKN0X/BinCtrl-Linux) |
| CallCtrl | Phone app: dialer, call history and in-call screen | [CallCtrl](https://github.com/VoidedKN0X/CallCtrl) | – |
| CameraCtrl | Private camera with RAW (DNG) on every lens | [CameraCtrl](https://github.com/VoidedKN0X/CameraCtrl) | [CameraCtrl-Linux](https://github.com/VoidedKN0X/CameraCtrl-Linux) |
| ChatCtrl | Matrix chat client for matrix.org and self-hosted Synapse | [ChatCtrl](https://github.com/VoidedKN0X/ChatCtrl) | [ChatCtrl-Linux](https://github.com/VoidedKN0X/ChatCtrl-Linux) |
| ClockCtrl | Alarms, timers, stopwatch and world clock | [ClockCtrl](https://github.com/VoidedKN0X/ClockCtrl) | [ClockCtrl-Linux](https://github.com/VoidedKN0X/ClockCtrl-Linux) |
| ContactCtrl | Contacts: browse, edit, import and export | [ContactCtrl](https://github.com/VoidedKN0X/ContactCtrl) | – |
| CordCtrl | Unofficial, native Discord client | [CordCtrl](https://github.com/VoidedKN0X/CordCtrl) | [CordCtrl-Linux](https://github.com/VoidedKN0X/CordCtrl-Linux) |
| CraftyCtrl | Manage Minecraft servers on Crafty Controller | [CraftyCtrl](https://github.com/VoidedKN0X/CraftyCtrl) | [CraftyCtrl-Linux](https://github.com/VoidedKN0X/CraftyCtrl-Linux) |
| DateCtrl | Calendar for the calendars on your phone and your accounts | [DateCtrl](https://github.com/VoidedKN0X/DateCtrl) | [DateCtrl-Linux](https://github.com/VoidedKN0X/DateCtrl-Linux) |
| DiagCtrl | Offline phone tests and reports | [DiagCtrl](https://github.com/VoidedKN0X/DiagCtrl) | – |
| DocCtrl | Private, offline viewer for PDFs, e-books and comics | [DocCtrl](https://github.com/VoidedKN0X/DocCtrl) | [DocCtrl-Linux](https://github.com/VoidedKN0X/DocCtrl-Linux) |
| FilesCtrl | File manager with NFS, SMB, SFTP, FTP and WebDAV | [FilesCtrl](https://github.com/VoidedKN0X/FilesCtrl) | [FilesCtrl-Linux](https://github.com/VoidedKN0X/FilesCtrl-Linux) |
| FluxCtrl | Native Fluxer chat client with voice and video calls | [FluxCtrl](https://github.com/VoidedKN0X/FluxCtrl) | [FluxCtrl-Linux](https://github.com/VoidedKN0X/FluxCtrl-Linux) |
| FrigateCtrl | Watch and review your Frigate NVR cameras | [FrigateCtrl](https://github.com/VoidedKN0X/FrigateCtrl) | [FrigateCtrl-Linux](https://github.com/VoidedKN0X/FrigateCtrl-Linux) |
| GalleryCtrl | Private, offline gallery with an encrypted vault | [GalleryCtrl](https://github.com/VoidedKN0X/GalleryCtrl) | [GalleryCtrl-Linux](https://github.com/VoidedKN0X/GalleryCtrl-Linux) |
| HomeCtrl | Native app for your Home Assistant | [HomeCtrl](https://github.com/VoidedKN0X/HomeCtrl) | [HomeCtrl-Linux](https://github.com/VoidedKN0X/HomeCtrl-Linux) |
| ImmichCtrl | Photos and backup for your Immich server | [ImmichCtrl](https://github.com/VoidedKN0X/ImmichCtrl) | [ImmichCtrl-Linux](https://github.com/VoidedKN0X/ImmichCtrl-Linux) |
| JellyCtrl | Movies, shows, music and Live TV from Jellyfin | [JellyCtrl](https://github.com/VoidedKN0X/JellyCtrl) | [JellyCtrl-Linux](https://github.com/VoidedKN0X/JellyCtrl-Linux) |
| LijnCtrl | Live De Lijn bus and tram departures | [LijnCtrl](https://github.com/VoidedKN0X/LijnCtrl) | [LijnCtrl-Linux](https://github.com/VoidedKN0X/LijnCtrl-Linux) |
| LinkCtrl | Connect your phone and computer (KDE Connect) | [LinkCtrl](https://github.com/VoidedKN0X/LinkCtrl) | [LinkCtrl-Linux](https://github.com/VoidedKN0X/LinkCtrl-Linux) |
| LumenCtrl | Private, offline photo and video editor | [LumenCtrl](https://github.com/VoidedKN0X/LumenCtrl) | [LumenCtrl-Linux](https://github.com/VoidedKN0X/LumenCtrl-Linux) |
| MailCtrl | Email for Gmail and Proton Mail | [MailCtrl](https://github.com/VoidedKN0X/MailCtrl) | [MailCtrl-Linux](https://github.com/VoidedKN0X/MailCtrl-Linux) |
| MapsCtrl | Private, offline maps and navigation | [MapsCtrl](https://github.com/VoidedKN0X/MapsCtrl) | [MapsCtrl-Linux](https://github.com/VoidedKN0X/MapsCtrl-Linux) |
| MemoCtrl | Notes on your Memos server | [MemoCtrl](https://github.com/VoidedKN0X/MemoCtrl) | [MemoCtrl-Linux](https://github.com/VoidedKN0X/MemoCtrl-Linux) |
| NaviCtrl | Music player for Navidrome servers | [NaviCtrl](https://github.com/VoidedKN0X/NaviCtrl) | [NaviCtrl-Linux](https://github.com/VoidedKN0X/NaviCtrl-Linux) |
| NtfyCtrl | Shared ntfy push service for the Ctrl apps, with topics and history | – | [NtfyCtrl-Linux](https://github.com/VoidedKN0X/NtfyCtrl-Linux) |
| PaperCtrl | Scan and browse documents on Paperless-ngx | [PaperCtrl](https://github.com/VoidedKN0X/PaperCtrl) | [PaperCtrl-Linux](https://github.com/VoidedKN0X/PaperCtrl-Linux) |
| PrintCtrl | Bambu Lab printers through Bambuddy, and Spoolman spools | [PrintCtrl](https://github.com/VoidedKN0X/PrintCtrl) | [PrintCtrl-Linux](https://github.com/VoidedKN0X/PrintCtrl-Linux) |
| ProxCtrl | Manage your Proxmox VE server | [ProxCtrl](https://github.com/VoidedKN0X/ProxCtrl) | [ProxCtrl-Linux](https://github.com/VoidedKN0X/ProxCtrl-Linux) |
| RecorderCtrl | Private, offline voice recorder | [RecorderCtrl](https://github.com/VoidedKN0X/RecorderCtrl) | [RecorderCtrl-Linux](https://github.com/VoidedKN0X/RecorderCtrl-Linux) |
| ReelCtrl | Video and music player for the files on your phone and network streams | [ReelCtrl](https://github.com/VoidedKN0X/ReelCtrl) | [ReelCtrl-Linux](https://github.com/VoidedKN0X/ReelCtrl-Linux) |
| RideCtrl | Offline maintenance, fuel and mod log for your vehicles | [RideCtrl](https://github.com/VoidedKN0X/RideCtrl) | [RideCtrl-Linux](https://github.com/VoidedKN0X/RideCtrl-Linux) |
| **SeerrCtrl** (this app) | Request movies and shows on Seerr / Jellyseerr | [SeerrCtrl](https://github.com/VoidedKN0X/SeerrCtrl) | [SeerrCtrl-Linux](https://github.com/VoidedKN0X/SeerrCtrl-Linux) |
| SendCtrl | Send files and text to nearby devices with LocalSend | [SendCtrl](https://github.com/VoidedKN0X/SendCtrl) | [SendCtrl-Linux](https://github.com/VoidedKN0X/SendCtrl-Linux) |
| ShutterCtrl | Remote control and photo transfer for Canon cameras | [ShutterCtrl](https://github.com/VoidedKN0X/ShutterCtrl) | – |
| SkyCtrl | Weather, air quality, pollen and warnings for your places | [SkyCtrl](https://github.com/VoidedKN0X/SkyCtrl) | [SkyCtrl-Linux](https://github.com/VoidedKN0X/SkyCtrl-Linux) |
| SoundCtrl | JBL headphones and speakers, without the account | [SoundCtrl](https://github.com/VoidedKN0X/SoundCtrl) | – |
| SumCtrl | Offline calculator, unit converter and work tools | [SumCtrl](https://github.com/VoidedKN0X/SumCtrl) | [SumCtrl-Linux](https://github.com/VoidedKN0X/SumCtrl-Linux) |
| SynapseCtrl | Administer your Matrix Synapse server | [SynapseCtrl](https://github.com/VoidedKN0X/SynapseCtrl) | [SynapseCtrl-Linux](https://github.com/VoidedKN0X/SynapseCtrl-Linux) |
| TalkCtrl | Cardo intercom settings, radio and updates | [TalkCtrl](https://github.com/VoidedKN0X/TalkCtrl) | – |
| TapoCtrl | Tapo plugs, bulbs and cameras on your home network | [TapoCtrl](https://github.com/VoidedKN0X/TapoCtrl) | [TapoCtrl-Linux](https://github.com/VoidedKN0X/TapoCtrl-Linux) |
| TextCtrl | Private SMS and MMS messaging | [TextCtrl](https://github.com/VoidedKN0X/TextCtrl) | – |
| TrueCtrl | Monitor and manage your TrueNAS server | [TrueCtrl](https://github.com/VoidedKN0X/TrueCtrl) | [TrueCtrl-Linux](https://github.com/VoidedKN0X/TrueCtrl-Linux) |
| TubeCtrl | YouTube without ads, with SponsorBlock, Return YouTube Dislike and DeArrow | [TubeCtrl](https://github.com/VoidedKN0X/TubeCtrl) | [TubeCtrl-Linux](https://github.com/VoidedKN0X/TubeCtrl-Linux) |
| VaultCtrl | Bitwarden and Vaultwarden password manager | [VaultCtrl](https://github.com/VoidedKN0X/VaultCtrl) | [VaultCtrl-Linux](https://github.com/VoidedKN0X/VaultCtrl-Linux) |
| WakeCtrl | Keep the screen awake, per app or while charging | [WakeCtrl](https://github.com/VoidedKN0X/WakeCtrl) | – |
| WrtCtrl | Manage your OpenWrt router | [WrtCtrl](https://github.com/VoidedKN0X/WrtCtrl) | [WrtCtrl-Linux](https://github.com/VoidedKN0X/WrtCtrl-Linux) |

## License

GPL-3.0-only, like SeerrCtrl. © VKNXWorks. SeerrCtrl is an independent app and isn't made by or
affiliated with the Seerr, Jellyseerr or Overseerr projects. Movie and series data comes from TMDB
through your server.
