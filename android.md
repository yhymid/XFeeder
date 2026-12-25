# Android apps: where a new version, a beta and an alpha come first

[← Index](README.md) · [Polski](android.pl.md)

Compared on **2026-12-25** with plain public GET requests, without a key or a login. Times are UTC. XFeeder reads every address in the tables since Beta 91faccc (`registries.rs`); GitHub's feeds could not be asked from here, so those repositories were checked with git alone.

**In short:**

1. **The app is on GitHub** → its tags or releases. First in all six cases that were checked: an hour to two days before Google Play, half an hour to three days before APKMirror.
2. **The beta is an app of its own** (Chrome Beta, Firefox Beta, Edge Canary, …) → its page at Google Play.
3. **Discord** → a tracker of its community: it had the seven versions that were checked 5 to 63 hours before APKMirror. **Chrome** → its own list.
4. **Instagram and WhatsApp** → two repositories on GitHub that note every version: 13 alphas of Instagram in nine days (APKMirror had two), WhatsApp 3.5 days before Uptodown.
5. **An ordinary stable version** → the page at Google Play. APKMirror mostly has it two days later.
6. **Everything else (X's alpha, betas of Viber, LinkedIn, Google)** → APKMirror.

The test channels of Google Play itself cannot be read without an account: `play.google.com/apps/testing/…` leads to the sign-in, a beta is shown to an account that joined the test, and a closed test (alpha) needs an invitation. XFeeder signs in nowhere.

## Betas and alphas

| App | Address | What it had on 2026-12-25 |
|---|---|---|
| Discord: alpha, beta, stable | https://tracker.vendetta.rocks/tracker/index | 361.5 Alpha, 360.12 Beta, 359.24 Stable |
| Chrome for Android: Canary, Dev, Beta, stable | https://chromiumdash.appspot.com/releases?platform=Android | 162.0.8239.0 Canary, 161.0.8219.7 Beta |
| Chrome Beta | https://play.google.com/store/apps/details?id=com.chrome.beta | 161.0.8219.7, Dec 16 |
| Chrome Dev | https://play.google.com/store/apps/details?id=com.chrome.dev | 162.0.8222.0, Dec 18 |
| Android System WebView Beta | https://play.google.com/store/apps/details?id=com.google.android.webview.beta | 161.0.8219.7, Dec 16 |
| Firefox Beta | https://play.google.com/store/apps/details?id=org.mozilla.firefox_beta | 163.0b7, Dec 21 |
| Firefox Nightly | https://play.google.com/store/apps/details?id=org.mozilla.fenix | 164.0a1, Dec 25 (the number stays the same for weeks) |
| Edge Beta | https://play.google.com/store/apps/details?id=com.microsoft.emmx.beta | 160.0.4443.34, Dec 22 |
| Edge Canary | https://play.google.com/store/apps/details?id=com.microsoft.emmx.canary | 162.0.4485.0, Dec 25 |
| Brave Beta | https://play.google.com/store/apps/details?id=com.brave.browser_beta | 1.103.53, Dec 22 |
| Brave Nightly | https://play.google.com/store/apps/details?id=com.brave.browser_nightly | 1.104.11, Dec 21 |
| Opera Beta | https://play.google.com/store/apps/details?id=com.opera.browser.beta | 106.0.5311.92041, Dec 21 |
| Vivaldi Snapshot | https://play.google.com/store/apps/details?id=com.vivaldi.browser.snapshot | 8.4.4254.120, Dec 22 |
| Vivaldi: snapshots and releases with what changed (Android, iOS, computers) | https://vivaldi.com/feed/ | 4254.120, Dec 22 |
| Samsung Browser Beta | https://play.google.com/store/apps/details?id=com.sec.android.app.sbrowser.beta | 31.0.1.8, Dec 22 |
| Instagram: every alpha ⚠️ | https://github.com/Iamzainnnn/InstaAlpha/releases | 461.0.0.0.95, Dec 25 |
| Instagram (some alphas) | https://instagram.en.uptodown.com/android | 461.0.0.0.82, Dec 25 |
| Threads (betas) | https://threads.en.uptodown.com/android | 461.0.0.0.71, Dec 24 |
| WhatsApp: versions from its own site, how many screens and texts are new | https://github.com/Elimeshi1/whatsapp-tracker/commits/master | 2.27.1.71, Dec 18 |
| WhatsApp (release candidate) | https://whatsapp-messenger.en.uptodown.com/android | 2.27.1.71, Dec 22 |
| Signal (betas, too) | https://signal-private-messenger.en.uptodown.com/android | 8.40.2, Dec 19 |
| Signal, tags on GitHub | https://github.com/signalapp/Signal-Android/tags | v8.40.2, Dec 18 (checked with git alone) |
| Telegram Beta, the official channel with what changed | https://t.me/TAndroidBeta | 13.5.0 (7483), Dec 25 |
| Telegram | https://t.me/TAndroidAPK | 13.4.6, Dec 7 |
| Telegram X | https://t.me/tgx_log | 0.29.3.1840, Dec 21 |
| WhatsApp: what a beta brings | https://t.me/WABetaInfo | new features described, almost every day |
| X, Viber, Google, LinkedIn, Duolingo, Adobe, Proton VPN and others | https://www.apkmirror.com/feed/ | X 12.55.0-beta.01, Viber 30.0.2 beta, F-Droid 2.1.0-alpha1 |

Discord's tracker is run by the community, so it may disappear one day ⚠️. It gives the numbers alone, not what changed; it asks Google Play with accounts that are in the tests.

InstaAlpha is a **modified** Instagram of somebody nobody knows ⚠️: its releases are here only as a sign that a new alpha is out. Do not install it; APKMirror or Uptodown have the real one.

## Stable versions at Google Play

The address of an app's page: `https://play.google.com/store/apps/details?id=<package>`. A post has the version, the day, "What's new" and the icon. A check is some 200 KB.

| App | Address | What it had on 2026-12-25 |
|---|---|---|
| Discord | https://play.google.com/store/apps/details?id=com.discord | 359.24 - Stable, Dec 19 |
| Steam | https://play.google.com/store/apps/details?id=com.valvesoftware.android.steam.community | 3.10.14, Nov 20 |
| Steam Link | https://play.google.com/store/apps/details?id=com.valvesoftware.steamlink | 1.4.9, Nov 24 |
| X | https://play.google.com/store/apps/details?id=com.twitter.android | 12.54.3-prod.01, Dec 25 |
| Messenger | https://play.google.com/store/apps/details?id=com.facebook.orca | 590.0.0.61.199, Dec 17 |
| Snapchat | https://play.google.com/store/apps/details?id=com.snapchat.android | 14.37.0.56, Dec 19 |
| Signal | https://play.google.com/store/apps/details?id=org.thoughtcrime.securesms | 8.39.5, Dec 16 |
| ChatGPT | https://play.google.com/store/apps/details?id=com.openai.chatgpt | 1.2026.349, Dec 21 |
| Claude | https://play.google.com/store/apps/details?id=com.anthropic.claude | 1.261223.19, Dec 25 |
| Firefox | https://play.google.com/store/apps/details?id=org.mozilla.firefox | 162.0.2, Dec 18 |
| Brave | https://play.google.com/store/apps/details?id=com.brave.browser | 1.101.68, Dec 22 |
| Minecraft | https://play.google.com/store/apps/details?id=com.mojang.minecraftpe | 1.26.71.1, Dec 14 |
| Fortnite | https://play.google.com/store/apps/details?id=com.epicgames.fortnite | 44.10.0, Dec 11 |
| Roblox | https://play.google.com/store/apps/details?id=com.roblox.client | 2.750.2046, Dec 12 |
| Pokémon GO | https://play.google.com/store/apps/details?id=com.nianticlabs.pokemongo | 0.441.2, Dec 11 |
| Genshin Impact | https://play.google.com/store/apps/details?id=com.miHoYo.GenshinImpact | 7.3.0, Dec 3 |
| League of Legends: Wild Rift | https://play.google.com/store/apps/details?id=com.riotgames.league.wildrift | 7.3.0.2813, Dec 17 |
| Brawl Stars | https://play.google.com/store/apps/details?id=com.supercell.brawlstars | 70.888, Nov 20 |
| mObywatel | https://play.google.com/store/apps/details?id=pl.nask.mobywatel | 4.96.0, Dec 4 |

**Without a number.** Apps with another version for every device come with the day of the update alone: Chrome, YouTube, WhatsApp, Instagram, Facebook, Spotify, Netflix, TikTok, Reddit, Viber, Duolingo, Telegram, Google Maps. Uptodown has a number for them: `https://youtube.en.uptodown.com/android`, `https://spotify.en.uptodown.com/android`, `https://tiktok.en.uptodown.com/android`, `https://telegram.en.uptodown.com/android`, …

## Open-source apps: releases on GitHub

A version is mostly here before it reaches a store (six cases below). Releases say what changed, betas and release candidates included. The third column is the newest tag and its day.

| App | Address | What it had on 2026-12-25 |
|---|---|---|
| Home Assistant (betas) | https://github.com/home-assistant/android/releases | 2026.12.4, Dec 23 |
| Brave: Nightly, Beta and stable, for every system | https://github.com/brave/brave-browser/releases | v1.104.11, Dec 21 |
| Thunderbird and K-9 Mail (betas) | https://github.com/thunderbird/thunderbird-android/releases | THUNDERBIRD_27_0b3, Dec 14 |
| Telegram X (betas) | https://github.com/TGX-Android/Telegram-X/releases | v0.29.3.1840-beta, Dec 21 |
| Element X | https://github.com/element-hq/element-x-android/releases | v26.12.3, Dec 17 |
| SimpleX Chat | https://github.com/simplex-chat/simplex-chat/releases | v7.1.10, Dec 18 |
| Bluesky | https://github.com/bluesky-social/social-app/releases | 1.139.1, Dec 9 |
| Mastodon | https://github.com/mastodon/mastodon-android/releases | v2.13.8, Nov 18 |
| Bitwarden | https://github.com/bitwarden/android/releases | v2026.12.0-bwpm, Dec 9 |
| KeePassDX | https://github.com/Kunzisoft/KeePassDX/releases | 4.6.3, Dec 24 |
| Proton VPN | https://github.com/ProtonVPN/android-app/releases | 5.22.38.0, Dec 15 |
| Proton Mail | https://github.com/ProtonMail/android-mail/releases | 7.12.14, Dec 8 |
| AdGuard | https://github.com/AdguardTeam/AdguardForAndroid/releases | v4.16.3, Dec 4 |
| Tailscale | https://github.com/tailscale/tailscale-android/releases | 1.106.7, Dec 16 |
| Syncthing-Fork (release candidates) | https://github.com/researchxxl/syncthing-android/releases | v2.2.1.0-rc.1, Dec 20 |
| Nextcloud (a developers' build every day) | https://github.com/nextcloud/android/releases | dev-20261224, Dec 24 |
| Immich (release candidates) | https://github.com/immich-app/immich/releases | v4.0.1, Dec 21 |
| Ente Photos and Auth (betas) | https://github.com/ente-io/ente/releases | auth-v4.4.28-beta, Dec 24 |
| KDE Connect | https://github.com/KDE/kdeconnect-android/releases | v1.37.8, Dec 22 |
| Obtainium | https://github.com/ImranR98/Obtainium/releases | v1.7.6, Dec 17 |
| Lawnchair (betas) | https://github.com/LawnchairLauncher/lawnchair/releases | v16.0.0-beta1.0, Dec 23 |
| Key Mapper | https://github.com/keymapperorg/KeyMapper/releases | v4.7.3, Dec 17 |
| microG | https://github.com/microg/GmsCore/releases | v0.3.19, Dec 18 |
| KernelSU | https://github.com/tiann/KernelSU/releases | v3.3.2, Dec 12 |
| Magisk | https://github.com/topjohnwu/Magisk/releases | v31.1, Oct 25 |
| Organic Maps | https://github.com/organicmaps/organicmaps/releases | 2026.12.23-1-android, Dec 23 |
| NewPipe | https://github.com/TeamNewPipe/NewPipe/releases | v0.29.3, Nov 10 |
| AntennaPod | https://github.com/AntennaPod/AntennaPod/releases | 3.13.0, Nov 8 |
| Kodi (alphas, betas, release candidates) | https://github.com/xbmc/xbmc/releases | 22.0rc2-Piers, Nov 9 |
| VLC (alphas) | https://github.com/videolan/vlc-android/releases | 3.80.0-alpha07, Oct 15 |
| Dolphin (GameCube, Wii) | https://github.com/dolphin-emu/dolphin/releases | 2612, Dec 24 |
| PPSSPP (PSP) | https://github.com/hrydgard/ppsspp/releases | v2.0.2, Dec 22 |
| Azahar (3DS, alphas) | https://github.com/azahar-emu/azahar/releases | 2128.0-alpha1, Dec 14 |
| Moonlight | https://github.com/moonlight-stream/moonlight-android/releases | v12.2, Sep 12 |

## Measured: who was first

The same version in several places. The earliest is bold; "–" means that this version was not found there, or the app is not there.

| Version | At its source | Google Play | Uptodown | APKMirror |
|---|---|---|---|---|
| Chrome Beta 161.0.8219.7 | **Dec 16 13:33** (chromiumdash) | Dec 16 13:48 | Dec 23 01:48 | – |
| Chrome Canary 162.0.8239.0 | **Dec 25 17:21** (chromiumdash) | Dec 25 17:28 | – | – |
| Brave Nightly 1.104.11 | **Dec 21 12:33** (GitHub) | Dec 21 13:50 | – | – |
| Brave Beta 1.103.53 | **Dec 22 04:03** (GitHub) | Dec 22 05:18 | – | – |
| Brave 1.101.68 | **Dec 22 01:32** (GitHub) | Dec 22 18:57 | – | Dec 25 16:11 |
| Signal 8.40.2 (beta) | **Dec 18 19:48** (GitHub) | – | Dec 19 03:44 | – |
| Home Assistant 2026.12.4 (beta) | **Dec 23 21:32** (GitHub) | – | – | Dec 23 22:02 |
| Key Mapper 4.7.3 | **Dec 17 17:22** (GitHub) | Dec 19 10:54 | – | Dec 23 02:46 |
| microG 0.3.19 | **Dec 18 21:05** (GitHub) | – | – | Dec 21 14:59 |
| Firefox Beta 163.0b7 | – | **Dec 21 14:31** | – (had 163.0b4) | Dec 22 14:18 |
| Edge Beta 160.0.4443.34 | – | **Dec 22 19:38** | – | Dec 23 00:31 |
| Edge 159.0.4402.72 | – | **Dec 22 01:22** | Dec 24 03:40 | Dec 25 11:53 |
| Opera Beta 106.0.5311.92041 | – | **Dec 21 13:32** | – | Dec 21 14:56 |
| Samsung Browser Beta 31.0.1.8 | – | **Dec 22 07:13** | Dec 23 08:16 | Dec 25 11:54 |
| Discord 361.5 (alpha) | **Dec 25 11:04** (tracker) | – | – | Dec 25 16:11 |
| Discord 360.12 (beta) | **Dec 24 05:47** (tracker) | – | – | Dec 25 16:11 |
| Discord 360.11 (alpha) | **Dec 21 07:49** (tracker) | – | – | Dec 22 17:14 |
| Discord 359.23 (beta) | **Dec 20 01:58** (tracker) | – | – | Dec 22 17:14 |
| Discord 360.8 (alpha) | **Dec 19 11:47** (tracker) | – | – | Dec 19 16:41 |
| Discord 359.21 (beta) | **Dec 19 05:50** (tracker) | – | – | Dec 19 16:41 |
| Discord 359.24 (stable) | Dec 20 07:55 (tracker) | **Dec 19 19:45** | – | Dec 21 22:26 |
| Instagram 461.0.0.0.82 (alpha) | **Dec 24 12:53** (GitHub) | – | Dec 25 10:05 | – |
| Instagram 461.0.0.0.65 (alpha) | Dec 23 14:09 (GitHub) | – | – | **Dec 23 13:22** |
| Instagram 461.0.0.0.22 (alpha) | **Dec 19 08:59** (GitHub) | – | – | Dec 19 15:41 |
| WhatsApp 2.27.1.71 | **Dec 18 22:00** (GitHub) | – | Dec 22 12:52 | – |
| Vivaldi Snapshot 4254.120 | Dec 22 13:11 (its blog) | **Dec 22 10:58** | – | – |
| X 12.54.3-prod.01 | – | **Dec 25 14:42** | Dec 25 19:22 | Dec 25 15:37 |
| Telegram 13.4.6 | **Dec 7 12:14** (its channel) | – | Dec 7 12:45 | – |
| Telegram X 0.29.3.1840 | **Dec 21 17:36** (its channel) | – | Dec 22 07:50 | – |
| Google 17.86.11 | – | – | **Dec 23 19:28** | Dec 25 11:55 |
| CapCut 20.8.0 | – | – (had 20.7.0) | **Dec 25 00:18** | Dec 25 11:57 |
| Opera Mini 99.10.2254.3733 | – | – | **Dec 24 10:09** | Dec 25 14:30 |
| YouTube Music 9.51.51 | – | – | Dec 24 06:54 | **Dec 23 02:06** |
| Threads 461.0.0.0.71 (beta) | – | – | Dec 24 04:16 | **Dec 23 19:13** |

The hours of Discord's tracker are from the history of [sunbird-tools/discord-tracker](https://github.com/sunbird-tools/discord-tracker), which asks it all the time and notes what changed: the tracker had the version at that hour at the latest. APKMirror's hours for Discord and Instagram are from copies of its pages in a search engine.

**Instagram's alphas from December 17 to 25.** GitHub: 461.0.0.0.0, .5, .22, .26, .32, .43, .50, .61, .65, .82, .88, .95 and one whose number was not seen. APKMirror: .22 and .65.

**Google Play and APKMirror in a larger sample.** From 240 entries of APKMirror (Dec 21–25) 111 apps were looked up at Google Play. 61 times both had the same version: APKMirror had it **48 hours later (median)**; a quarter came within 3 hours, a quarter after 129 or more. Five times APKMirror was earlier.

**Google Play is not always first.** Of 68 apps that tell a number, 13 had a newer version on APKMirror than on the store's page (ChatGPT 1.2026.356 and .349, CapCut, Slack, Evernote, Tesla, …): the store gives updates out step by step. Who wants to be sure puts both addresses in the channel; the same title is not posted twice (`OncePerChannel`).

## APKMirror: what its feed leaves out

`https://www.apkmirror.com/feed/` has the last ten entries and **only a part** of what is on the site. Discord, WhatsApp, Instagram, Threads, Messenger and Chrome Canary were in none of 240 entries, although their pages had new versions on these days. A filter for these names brings nothing.

Alphas and betas that did come on these days: X (alpha and beta), Viber, Google, Google Messages, Phone by Google, LinkedIn, Duolingo, Acrobat Reader, Tumblr, Proton VPN, Home Assistant, Solid Explorer, Samsung Browser Beta, Edge Beta, Firefox Beta and Nightly, Opera Beta, MiXplorer, F-Droid, PUBG Mobile Beta, Lawnchair, Windows App.

The feeds of single apps and the pages with lists answer a program that says its name with a check of the browser (403).

How often to ask: a check every 5 minutes missed nothing, every 10 minutes 1 of 480, every 30 minutes 1 of 58, every hour 1 of 23 (counted from the times of these 240 entries).

## The other sites

| Site | Betas and alphas | How fast | For XFeeder |
|---|---|---|---|
| Uptodown | some: Instagram, Threads, Signal, WhatsApp's candidates | first 7 times of 11 versions that APKMirror had, too | ✅ a program's page, with the second of publication. Discord, Viber and Reddit were not found there |
| Galaxy Store | Samsung Browser Beta; Samsung's own apps (Good Lock, One UI Home, Galaxy Wearable), many of them nowhere else | the same day as Google Play; it tells the day, not the hour | ✅ `https://galaxystore.samsung.com/detail/com.samsung.android.goodlock` |
| product-details.mozilla.org | Firefox Beta for Android | 163.0b7 at 15:30, an hour after Google Play | – (Google Play is faster and says what is new) |
| APKPure | for Discord, Viber and X only stable ones | Discord 359.24 on Dec 21, two days after Google Play | ❌ 403 for programs |
| APKCombo | for Discord and Viber only stable ones | Discord 359.24 on Dec 22 | ❌ 403 for programs |
| Aptoide | WhatsApp 2.27.2.2 on Dec 22, the newest beta of that day | X 12.54.2 on the same day as APKPure | ❌ pages 403; from here the API gave versions from other people's stores |
| Malavida | no | Discord 356.11 of Dec 4, three weeks behind | – |
| Softpedia | in the past | Discord 174.16, out of date | – |
| Softonic | no | Discord's page last changed on Nov 7, seven weeks before | – |
| AppBrain, APKFab | – | – | ❌ 403 for programs |
| edgeupdates.microsoft.com | Edge Beta and Canary for Android | slower than Google Play: Canary 4481 when the store had 4485 | – |

What is said of APKPure, APKCombo, Aptoide, Malavida and Softpedia is from copies of their pages in a search engine, not from the pages.

## In one channel

```json
{
  "Android": {
    "Webhook": "${DISCORD_WEBHOOK_ANDROID}",
    "TimeChecker": 10,
    "RSS": [
      "https://tracker.vendetta.rocks/tracker/index",
      "https://chromiumdash.appspot.com/releases?platform=Android&channel=Beta",
      "https://play.google.com/store/apps/details?id=org.mozilla.firefox_beta",
      "https://instagram.en.uptodown.com/android"
    ]
  },
  "Android: betas from APKMirror": {
    "Webhook": "${DISCORD_WEBHOOK_ANDROID}",
    "TimeChecker": 10,
    "RSS": ["https://www.apkmirror.com/feed/"],
    "Filters": { "Include": ["/^Pre-release$/"], "Fields": ["categories"] }
  }
}
```

Only alphas: `"Include": ["/^Alpha$/"]`. Without the Canaries, which come twice a day: `"Exclude": ["/^Canary$/"]`. Only some apps: `"Include": ["/^X \\d/", "Viber"], "Fields": ["title"]`.

## What is not here, and why

- **Google Play's private API** (Aurora Store and Discord's trackers use it): it needs a Google account and a token; the rules of this collection and of XFeeder do not allow that.
- **`discord.com/api/updates`** (Discord for computers): `robots.txt` forbids `/api`. The versions for Linux are at [Flathub and Arch](software.md).
- **F-Droid**: the site's `robots.txt` shuts AI bots out, so it was not read. Its apps mostly have releases on GitHub or GitLab.
- **Channels with APK files from people nobody knows**: nobody knows what is in them.
