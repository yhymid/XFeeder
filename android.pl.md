# Aplikacje na Androida: gdzie nowa wersja, beta i alpha są najszybciej

[← Spis](README.pl.md) · [English](android.md)

Porównane **2026-12-25** zwykłymi publicznymi zapytaniami GET, bez klucza i bez logowania. Godziny są w UTC (w Polsce zimą o godzinę później). XFeeder czyta wszystkie adresy z tabel od Beta 91faccc (`registries.rs`); feedów GitHuba nie dało się stąd zapytać, więc te repozytoria są sprawdzone samym gitem.

**W skrócie:**

1. **Aplikacja jest na GitHubie** → jej tagi albo wydania. We wszystkich sześciu sprawdzonych przypadkach pierwsze: od godziny do dwóch dni przed Google Play, od pół godziny do trzech dni przed APKMirror.
2. **Beta jest osobną aplikacją** (Chrome Beta, Firefox Beta, Edge Canary, …) → jej strona w Google Play.
3. **Discord** → tracker społeczności: siedem sprawdzonych wersji miał od 5 do 63 godzin przed APKMirror. **Chrome** → jego własna lista.
4. **Instagram i WhatsApp** → dwa repozytoria na GitHubie, które zapisują każdą wersję: 13 alph Instagrama w dziewięć dni (APKMirror miał dwie), WhatsApp 3,5 dnia przed Uptodown.
5. **Zwykła wersja stabilna** → strona w Google Play. APKMirror ma ją przeważnie dwa dni później.
6. **Wszystko inne (alpha X, beta Vibera, LinkedIna, Google)** → APKMirror.

Kanałów testowych samego Google Play nie da się czytać bez konta: strona `play.google.com/apps/testing/…` odsyła do logowania, betę widzi konto zapisane do testów, a do testów zamkniętych (alpha) trzeba zaproszenia. XFeeder nigdzie się nie loguje.

## Bety i alphy

| Aplikacja | Adres | Co było 25.12.2026 |
|---|---|---|
| Discord: alpha, beta, stabilna | https://tracker.vendetta.rocks/tracker/index | 361.5 Alpha, 360.12 Beta, 359.24 Stable |
| Chrome na Androida: Canary, Dev, Beta, stabilna | https://chromiumdash.appspot.com/releases?platform=Android | 162.0.8239.0 Canary, 161.0.8219.7 Beta |
| Chrome Beta | https://play.google.com/store/apps/details?id=com.chrome.beta | 161.0.8219.7, 16.12 |
| Chrome Dev | https://play.google.com/store/apps/details?id=com.chrome.dev | 162.0.8222.0, 18.12 |
| Android System WebView Beta | https://play.google.com/store/apps/details?id=com.google.android.webview.beta | 161.0.8219.7, 16.12 |
| Firefox Beta | https://play.google.com/store/apps/details?id=org.mozilla.firefox_beta | 163.0b7, 21.12 |
| Firefox Nightly | https://play.google.com/store/apps/details?id=org.mozilla.fenix | 164.0a1, 25.12 (numer jest ten sam przez tygodnie) |
| Edge Beta | https://play.google.com/store/apps/details?id=com.microsoft.emmx.beta | 160.0.4443.34, 22.12 |
| Edge Canary | https://play.google.com/store/apps/details?id=com.microsoft.emmx.canary | 162.0.4485.0, 25.12 |
| Brave Beta | https://play.google.com/store/apps/details?id=com.brave.browser_beta | 1.103.53, 22.12 |
| Brave Nightly | https://play.google.com/store/apps/details?id=com.brave.browser_nightly | 1.104.11, 21.12 |
| Opera Beta | https://play.google.com/store/apps/details?id=com.opera.browser.beta | 106.0.5311.92041, 21.12 |
| Vivaldi Snapshot | https://play.google.com/store/apps/details?id=com.vivaldi.browser.snapshot | 8.4.4254.120, 22.12 |
| Vivaldi: snapshoty i wydania z listą zmian (Android, iOS, komputery) | https://vivaldi.com/feed/ | 4254.120, 22.12 |
| Samsung Browser Beta | https://play.google.com/store/apps/details?id=com.sec.android.app.sbrowser.beta | 31.0.1.8, 22.12 |
| Instagram: każda alpha ⚠️ | https://github.com/Iamzainnnn/InstaAlpha/releases | 461.0.0.0.95, 25.12 |
| Instagram (niektóre alphy) | https://instagram.en.uptodown.com/android | 461.0.0.0.82, 25.12 |
| Threads (bety) | https://threads.en.uptodown.com/android | 461.0.0.0.71, 24.12 |
| WhatsApp: wersje z jego strony, ile doszło ekranów i tekstów | https://github.com/Elimeshi1/whatsapp-tracker/commits/master | 2.27.1.71, 18.12 |
| WhatsApp (kandydat do wydania) | https://whatsapp-messenger.en.uptodown.com/android | 2.27.1.71, 22.12 |
| Signal (także bety) | https://signal-private-messenger.en.uptodown.com/android | 8.40.2, 19.12 |
| Signal, tagi na GitHubie | https://github.com/signalapp/Signal-Android/tags | v8.40.2, 18.12 (sprawdzone samym gitem) |
| Telegram Beta, oficjalny kanał z listą zmian | https://t.me/TAndroidBeta | 13.5.0 (7483), 25.12 |
| Telegram | https://t.me/TAndroidAPK | 13.4.6, 7.12 |
| Telegram X | https://t.me/tgx_log | 0.29.3.1840, 21.12 |
| WhatsApp: co przynosi beta | https://t.me/WABetaInfo | opis nowych funkcji, prawie codziennie |
| X, Viber, Google, LinkedIn, Duolingo, Adobe, Proton VPN i inne | https://www.apkmirror.com/feed/ | X 12.55.0-beta.01, Viber 30.0.2 beta, F-Droid 2.1.0-alpha1 |

Tracker Discorda prowadzi społeczność, więc może kiedyś zniknąć ⚠️. Podaje same numery wersji, bez opisu zmian; pyta Google Play kontami, które są w testach.

InstaAlpha to **przerobiony** Instagram nieznanej osoby ⚠️: jego wydania są tu tylko sygnałem, że wyszła nowa alpha. Nie instaluj go; prawdziwą alphę ma APKMirror albo Uptodown.

## Wersje stabilne w Google Play

Adres strony aplikacji: `https://play.google.com/store/apps/details?id=<pakiet>`. Post ma numer wersji, dzień, „Co nowego” i ikonę. Sprawdzenie to około 200 KB.

| Aplikacja | Adres | Co było 25.12.2026 |
|---|---|---|
| Discord | https://play.google.com/store/apps/details?id=com.discord | 359.24 - Stable, 19.12 |
| Steam | https://play.google.com/store/apps/details?id=com.valvesoftware.android.steam.community | 3.10.14, 20.11 |
| Steam Link | https://play.google.com/store/apps/details?id=com.valvesoftware.steamlink | 1.4.9, 24.11 |
| X | https://play.google.com/store/apps/details?id=com.twitter.android | 12.54.3-prod.01, 25.12 |
| Messenger | https://play.google.com/store/apps/details?id=com.facebook.orca | 590.0.0.61.199, 17.12 |
| Snapchat | https://play.google.com/store/apps/details?id=com.snapchat.android | 14.37.0.56, 19.12 |
| Signal | https://play.google.com/store/apps/details?id=org.thoughtcrime.securesms | 8.39.5, 16.12 |
| ChatGPT | https://play.google.com/store/apps/details?id=com.openai.chatgpt | 1.2026.349, 21.12 |
| Claude | https://play.google.com/store/apps/details?id=com.anthropic.claude | 1.261223.19, 25.12 |
| Firefox | https://play.google.com/store/apps/details?id=org.mozilla.firefox | 162.0.2, 18.12 |
| Brave | https://play.google.com/store/apps/details?id=com.brave.browser | 1.101.68, 22.12 |
| Minecraft | https://play.google.com/store/apps/details?id=com.mojang.minecraftpe | 1.26.71.1, 14.12 |
| Fortnite | https://play.google.com/store/apps/details?id=com.epicgames.fortnite | 44.10.0, 11.12 |
| Roblox | https://play.google.com/store/apps/details?id=com.roblox.client | 2.750.2046, 12.12 |
| Pokémon GO | https://play.google.com/store/apps/details?id=com.nianticlabs.pokemongo | 0.441.2, 11.12 |
| Genshin Impact | https://play.google.com/store/apps/details?id=com.miHoYo.GenshinImpact | 7.3.0, 3.12 |
| League of Legends: Wild Rift | https://play.google.com/store/apps/details?id=com.riotgames.league.wildrift | 7.3.0.2813, 17.12 |
| Brawl Stars | https://play.google.com/store/apps/details?id=com.supercell.brawlstars | 70.888, 20.11 |
| mObywatel | https://play.google.com/store/apps/details?id=pl.nask.mobywatel | 4.96.0, 4.12 |

**Bez numeru wersji.** Aplikacje, które mają inną wersję dla każdego urządzenia, dostają w poście sam dzień aktualizacji: Chrome, YouTube, WhatsApp, Instagram, Facebook, Spotify, Netflix, TikTok, Reddit, Viber, Duolingo, Telegram, Mapy Google. Numer ma wtedy Uptodown: `https://youtube.en.uptodown.com/android`, `https://spotify.en.uptodown.com/android`, `https://tiktok.en.uptodown.com/android`, `https://telegram.en.uptodown.com/android`, …

## Aplikacje z otwartym kodem: wydania na GitHubie

Tu wersja jest zwykle, zanim trafi do sklepu (sześć przypadków niżej). Wydania mają listę zmian, także bety i wersje RC. Trzecia kolumna to najnowszy tag i jego dzień.

| Aplikacja | Adres | Co było 25.12.2026 |
|---|---|---|
| Home Assistant (bety) | https://github.com/home-assistant/android/releases | 2026.12.4, 23.12 |
| Brave: Nightly, Beta i stabilna, na wszystkie systemy | https://github.com/brave/brave-browser/releases | v1.104.11, 21.12 |
| Thunderbird i K-9 Mail (bety) | https://github.com/thunderbird/thunderbird-android/releases | THUNDERBIRD_27_0b3, 14.12 |
| Telegram X (bety) | https://github.com/TGX-Android/Telegram-X/releases | v0.29.3.1840-beta, 21.12 |
| Element X | https://github.com/element-hq/element-x-android/releases | v26.12.3, 17.12 |
| SimpleX Chat | https://github.com/simplex-chat/simplex-chat/releases | v7.1.10, 18.12 |
| Bluesky | https://github.com/bluesky-social/social-app/releases | 1.139.1, 9.12 |
| Mastodon | https://github.com/mastodon/mastodon-android/releases | v2.13.8, 18.11 |
| Bitwarden | https://github.com/bitwarden/android/releases | v2026.12.0-bwpm, 9.12 |
| KeePassDX | https://github.com/Kunzisoft/KeePassDX/releases | 4.6.3, 24.12 |
| Proton VPN | https://github.com/ProtonVPN/android-app/releases | 5.22.38.0, 15.12 |
| Proton Mail | https://github.com/ProtonMail/android-mail/releases | 7.12.14, 8.12 |
| AdGuard | https://github.com/AdguardTeam/AdguardForAndroid/releases | v4.16.3, 4.12 |
| Tailscale | https://github.com/tailscale/tailscale-android/releases | 1.106.7, 16.12 |
| Syncthing-Fork (wersje RC) | https://github.com/researchxxl/syncthing-android/releases | v2.2.1.0-rc.1, 20.12 |
| Nextcloud (wersja deweloperska co dzień) | https://github.com/nextcloud/android/releases | dev-20261224, 24.12 |
| Immich (wersje RC) | https://github.com/immich-app/immich/releases | v4.0.1, 21.12 |
| Ente Photos i Auth (bety) | https://github.com/ente-io/ente/releases | auth-v4.4.28-beta, 24.12 |
| KDE Connect | https://github.com/KDE/kdeconnect-android/releases | v1.37.8, 22.12 |
| Obtainium | https://github.com/ImranR98/Obtainium/releases | v1.7.6, 17.12 |
| Lawnchair (bety) | https://github.com/LawnchairLauncher/lawnchair/releases | v16.0.0-beta1.0, 23.12 |
| Key Mapper | https://github.com/keymapperorg/KeyMapper/releases | v4.7.3, 17.12 |
| microG | https://github.com/microg/GmsCore/releases | v0.3.19, 18.12 |
| KernelSU | https://github.com/tiann/KernelSU/releases | v3.3.2, 12.12 |
| Magisk | https://github.com/topjohnwu/Magisk/releases | v31.1, 25.10 |
| Organic Maps | https://github.com/organicmaps/organicmaps/releases | 2026.12.23-1-android, 23.12 |
| NewPipe | https://github.com/TeamNewPipe/NewPipe/releases | v0.29.3, 10.11 |
| AntennaPod | https://github.com/AntennaPod/AntennaPod/releases | 3.13.0, 8.11 |
| Kodi (alphy, bety, wersje RC) | https://github.com/xbmc/xbmc/releases | 22.0rc2-Piers, 9.11 |
| VLC (alphy) | https://github.com/videolan/vlc-android/releases | 3.80.0-alpha07, 15.10 |
| Dolphin (GameCube, Wii) | https://github.com/dolphin-emu/dolphin/releases | 2612, 24.12 |
| PPSSPP (PSP) | https://github.com/hrydgard/ppsspp/releases | v2.0.2, 22.12 |
| Azahar (3DS, alphy) | https://github.com/azahar-emu/azahar/releases | 2128.0-alpha1, 14.12 |
| Moonlight | https://github.com/moonlight-stream/moonlight-android/releases | v12.2, 12.9 |

## Zmierzone: kto był pierwszy

Ta sama wersja w kilku miejscach. Pogrubione jest najwcześniejsze; „–” znaczy, że tej wersji tam nie znalazłem albo aplikacji nie ma.

| Wersja | U źródła | Google Play | Uptodown | APKMirror |
|---|---|---|---|---|
| Chrome Beta 161.0.8219.7 | **16.12 13:33** (chromiumdash) | 16.12 13:48 | 23.12 01:48 | – |
| Chrome Canary 162.0.8239.0 | **25.12 17:21** (chromiumdash) | 25.12 17:28 | – | – |
| Brave Nightly 1.104.11 | **21.12 12:33** (GitHub) | 21.12 13:50 | – | – |
| Brave Beta 1.103.53 | **22.12 04:03** (GitHub) | 22.12 05:18 | – | – |
| Brave 1.101.68 | **22.12 01:32** (GitHub) | 22.12 18:57 | – | 25.12 16:11 |
| Signal 8.40.2 (beta) | **18.12 19:48** (GitHub) | – | 19.12 03:44 | – |
| Home Assistant 2026.12.4 (beta) | **23.12 21:32** (GitHub) | – | – | 23.12 22:02 |
| Key Mapper 4.7.3 | **17.12 17:22** (GitHub) | 19.12 10:54 | – | 23.12 02:46 |
| microG 0.3.19 | **18.12 21:05** (GitHub) | – | – | 21.12 14:59 |
| Firefox Beta 163.0b7 | – | **21.12 14:31** | – (miał 163.0b4) | 22.12 14:18 |
| Edge Beta 160.0.4443.34 | – | **22.12 19:38** | – | 23.12 00:31 |
| Edge 159.0.4402.72 | – | **22.12 01:22** | 24.12 03:40 | 25.12 11:53 |
| Opera Beta 106.0.5311.92041 | – | **21.12 13:32** | – | 21.12 14:56 |
| Samsung Browser Beta 31.0.1.8 | – | **22.12 07:13** | 23.12 08:16 | 25.12 11:54 |
| Discord 361.5 (alpha) | **25.12 11:04** (tracker) | – | – | 25.12 16:11 |
| Discord 360.12 (beta) | **24.12 05:47** (tracker) | – | – | 25.12 16:11 |
| Discord 360.11 (alpha) | **21.12 07:49** (tracker) | – | – | 22.12 17:14 |
| Discord 359.23 (beta) | **20.12 01:58** (tracker) | – | – | 22.12 17:14 |
| Discord 360.8 (alpha) | **19.12 11:47** (tracker) | – | – | 19.12 16:41 |
| Discord 359.21 (beta) | **19.12 05:50** (tracker) | – | – | 19.12 16:41 |
| Discord 359.24 (stabilna) | 20.12 07:55 (tracker) | **19.12 19:45** | – | 21.12 22:26 |
| Instagram 461.0.0.0.82 (alpha) | **24.12 12:53** (GitHub) | – | 25.12 10:05 | – |
| Instagram 461.0.0.0.65 (alpha) | 23.12 14:09 (GitHub) | – | – | **23.12 13:22** |
| Instagram 461.0.0.0.22 (alpha) | **19.12 08:59** (GitHub) | – | – | 19.12 15:41 |
| WhatsApp 2.27.1.71 | **18.12 22:00** (GitHub) | – | 22.12 12:52 | – |
| Vivaldi Snapshot 4254.120 | 22.12 13:11 (jego blog) | **22.12 10:58** | – | – |
| X 12.54.3-prod.01 | – | **25.12 14:42** | 25.12 19:22 | 25.12 15:37 |
| Telegram 13.4.6 | **7.12 12:14** (kanał na Telegramie) | – | 7.12 12:45 | – |
| Telegram X 0.29.3.1840 | **21.12 17:36** (kanał na Telegramie) | – | 22.12 07:50 | – |
| Google 17.86.11 | – | – | **23.12 19:28** | 25.12 11:55 |
| CapCut 20.8.0 | – | – (miał 20.7.0) | **25.12 00:18** | 25.12 11:57 |
| Opera Mini 99.10.2254.3733 | – | – | **24.12 10:09** | 25.12 14:30 |
| YouTube Music 9.51.51 | – | – | 24.12 06:54 | **23.12 02:06** |
| Threads 461.0.0.0.71 (beta) | – | – | 24.12 04:16 | **23.12 19:13** |

Godziny trackera Discorda są z historii [sunbird-tools/discord-tracker](https://github.com/sunbird-tools/discord-tracker), który pyta go na okrągło i zapisuje zmiany: tracker miał wersję najpóźniej o tej godzinie. Godziny APKMirror dla Discorda i Instagrama są z kopii jego stron w wyszukiwarce.

**Alphy Instagrama od 17 do 25.12.** GitHub: 461.0.0.0.0, .5, .22, .26, .32, .43, .50, .61, .65, .82, .88, .95 i jedna, której numeru nie widziałem. APKMirror: .22 i .65.

**Google Play i APKMirror na większej próbie.** Z 240 wpisów APKMirror (21–25.12) wybrałem 111 aplikacji i zapytałem o nie Google Play. 61 razy ta sama wersja była w obu miejscach: APKMirror miał ją później o **48 godzin (mediana)**; ćwierć przypadków mieściła się w 3 godzinach, ćwierć przekroczyła 129. Pięć razy APKMirror był wcześniej.

**Google Play nie zawsze jest pierwszy.** Z 68 aplikacji, które podają numer, 13 miało na APKMirror nowszą wersję niż na stronie sklepu (ChatGPT 1.2026.356 wobec .349, CapCut, Slack, Evernote, Tesla, …): sklep wydaje aktualizacje stopniowo. Kto chce mieć pewność, daje do kanału oba adresy; ten sam tytuł nie wychodzi dwa razy (`OncePerChannel`).

## APKMirror: czego nie ma w feedzie

`https://www.apkmirror.com/feed/` to dziesięć ostatnich wpisów i **tylko część** tego, co jest na stronie. W 240 wpisach nie było ani razu Discorda, WhatsAppa, Instagrama, Threads, Messengera i Chrome Canary, choć ich strony miały w tych dniach nowe wersje. Filtr na te nazwy nic nie da.

Alphy i bety, które w tych dniach przyszły: X (alpha i beta), Viber, Google, Google Messages, Telefon Google, LinkedIn, Duolingo, Acrobat Reader, Tumblr, Proton VPN, Home Assistant, Solid Explorer, Samsung Browser Beta, Edge Beta, Firefox Beta i Nightly, Opera Beta, MiXplorer, F-Droid, PUBG Mobile Beta, Lawnchair, Windows App.

Feedy pojedynczych aplikacji i strony z listami odpowiadają programowi, który się przedstawia, sprawdzeniem przeglądarki (403).

Jak często pytać: sprawdzanie co 5 minut nie zgubiło niczego, co 10 minut 1 z 480, co 30 minut 1 z 58, co godzinę 1 z 23 (policzone z godzin tych 240 wpisów).

## Pozostałe strony

| Strona | Bety i alphy | Jak szybko | Dla XFeedera |
|---|---|---|---|
| Uptodown | czasem: Instagram, Threads, Signal, WhatsApp RC | z 11 wersji, które miał też APKMirror, 7 razy był pierwszy | ✅ strona programu, z sekundą publikacji. Discorda, Vibera ani Reddita tam nie znalazłem |
| Galaxy Store | Samsung Browser Beta; własne aplikacje Samsunga (Good Lock, One UI Home, Galaxy Wearable), wiele tylko tam | ten sam dzień co Google Play; podaje dzień, bez godziny | ✅ `https://galaxystore.samsung.com/detail/com.samsung.android.goodlock` |
| product-details.mozilla.org | Firefox Beta na Androida | 163.0b7 o 15:30, godzinę po Google Play | – (Google Play jest szybszy i ma opis) |
| APKPure | przy Discordzie, Viberze i X tylko stabilne | Discord 359.24 z 21.12, dwa dni po Google Play | ❌ 403 dla programów |
| APKCombo | przy Discordzie i Viberze tylko stabilne | Discord 359.24 z 22.12 | ❌ 403 dla programów |
| Aptoide | WhatsApp 2.27.2.2 z 22.12, najnowsza beta tego dnia | X 12.54.2 tego samego dnia co APKPure | ❌ strony 403; API z tego miejsca dawało wersje z cudzych sklepów |
| Malavida | nie | Discord 356.11 z 4.12, trzy tygodnie w tyle | – |
| Softpedia | dawniej | Discord 174.16, nieaktualna | – |
| Softonic | nie | strona Discorda zmieniona 7.11, siedem tygodni wcześniej | – |
| AppBrain, APKFab | – | – | ❌ 403 dla programów |
| edgeupdates.microsoft.com | Edge Beta i Canary na Androida | wolniej niż Google Play: Canary 4481, gdy sklep miał 4485 | – |

O APKPure, APKCombo, Aptoide, Malavidzie i Softpedii wiem z kopii ich stron w wyszukiwarce, nie z samych stron.

## Jak to włożyć do jednego kanału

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
  "Android: bety z APKMirror": {
    "Webhook": "${DISCORD_WEBHOOK_ANDROID}",
    "TimeChecker": 10,
    "RSS": ["https://www.apkmirror.com/feed/"],
    "Filters": { "Include": ["/^Pre-release$/"], "Fields": ["categories"] }
  }
}
```

Tylko alphy: `"Include": ["/^Alpha$/"]`. Bez Canary, które wychodzi dwa razy dziennie: `"Exclude": ["/^Canary$/"]`. Tylko wybrane aplikacje: `"Include": ["/^X \\d/", "Viber"], "Fields": ["title"]`.

## Czego tu nie ma i dlaczego

- **Prywatne API Google Play** (używają go Aurora Store i trackery Discorda): wymaga konta Google i tokenu; zasady tej bazy i XFeedera na to nie pozwalają.
- **`discord.com/api/updates`** (Discord na komputery): `robots.txt` zabrania `/api`. Wersje dla Linuksa są we [Flathubie i w Archu](software.pl.md).
- **F-Droid**: `robots.txt` strony wyklucza boty AI, więc jej nie czytałem. Aplikacje stamtąd mają zwykle wydania na GitHubie albo GitLabie.
- **Kanały z plikami APK od nieznanych osób**: nie wiadomo, co w nich jest.
