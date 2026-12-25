# Aplikacje na Androida: gdzie nowa wersja, beta i alpha są najszybciej

[← Spis](README.pl.md) · [English](android.md)

Porównane **2026-12-25** zwykłymi publicznymi zapytaniami GET, bez klucza i bez logowania. Godziny są w UTC (w Polsce zimą o godzinę później). XFeeder czyta wszystkie adresy z tabel od Beta c060d9a (`registries.rs`).

**W skrócie:**

1. **Aplikacja jest na GitHubie** → jej tagi albo wydania. We wszystkich sześciu sprawdzonych przypadkach pierwsze: od godziny do dwóch dni przed Google Play, od pół godziny do trzech dni przed APKMirror.
2. **Beta jest osobną aplikacją** (Chrome Beta, Firefox Beta, Edge Canary, …) → jej strona w Google Play.
3. **Discord i Chrome** → mają własne listy wszystkich kanałów, patrz niżej.
4. **Zwykła wersja stabilna** → strona w Google Play. APKMirror ma ją przeważnie dwa dni później.
5. **Wszystko inne (alpha X, beta Vibera, LinkedIna, Google)** → APKMirror, a dla Instagrama, WhatsAppa i Signala Uptodown.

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
| Samsung Browser Beta | https://play.google.com/store/apps/details?id=com.sec.android.app.sbrowser.beta | 31.0.1.8, 22.12 |
| Instagram (alphy) | https://instagram.en.uptodown.com/android | 461.0.0.0.82, 25.12 |
| Threads (bety) | https://threads.en.uptodown.com/android | 461.0.0.0.71, 24.12 |
| WhatsApp (kandydat do wydania) | https://whatsapp-messenger.en.uptodown.com/android | 2.27.1.71, 22.12 |
| Signal (także bety) | https://signal-private-messenger.en.uptodown.com/android | 8.40.2, 19.12 |
| Signal, tagi na GitHubie | https://github.com/signalapp/Signal-Android/tags | v8.40.2, 18.12 (sprawdzone samym gitem) |
| Telegram | https://t.me/TAndroidAPK | 13.4.6, 7.12 |
| Telegram X | https://t.me/tgx_log | 0.29.3.1840, 21.12 |
| WhatsApp: co przynosi beta | https://t.me/WABetaInfo | opis nowych funkcji, prawie codziennie |
| X, Viber, Google, LinkedIn, Duolingo, Adobe, Proton VPN i inne | https://www.apkmirror.com/feed/ | X 12.55.0-beta.01, Viber 30.0.2 beta, F-Droid 2.1.0-alpha1 |

Tracker Discorda prowadzi społeczność, więc może kiedyś zniknąć ⚠️. Tracker podaje same numery wersji, bez opisu zmian; pyta Google Play kontami, które są w testach.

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
| Discord 359.24 | – | **19.12 19:45** | – | 21.12 22:26 |
| X 12.54.3-prod.01 | – | **25.12 14:42** | 25.12 19:22 | 25.12 15:37 |
| Telegram 13.4.6 | **7.12 12:14** (kanał na Telegramie) | – | 7.12 12:45 | – |
| Telegram X 0.29.3.1840 | **21.12 17:36** (kanał na Telegramie) | – | 22.12 07:50 | – |
| Google 17.86.11 | – | – | **23.12 19:28** | 25.12 11:55 |
| CapCut 20.8.0 | – | – (miał 20.7.0) | **25.12 00:18** | 25.12 11:57 |
| Opera Mini 99.10.2254.3733 | – | – | **24.12 10:09** | 25.12 14:30 |
| YouTube Music 9.51.51 | – | – | 24.12 06:54 | **23.12 02:06** |
| Threads 461.0.0.0.71 (beta) | – | – | 24.12 04:16 | **23.12 19:13** |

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
| APKPure | przy Discordzie, Viberze i X tylko stabilne | Discord 359.24 z 21.12, dwa dni po Google Play | ❌ 403 dla programów |
| APKCombo | przy Discordzie i Viberze tylko stabilne | Discord 359.24 z 22.12 | ❌ 403 dla programów |
| Aptoide | WhatsApp 2.27.2.2 z 22.12, najnowsza beta tego dnia | X 12.54.2 tego samego dnia co APKPure | ❌ strony 403; API z tego miejsca dawało wersje z cudzych sklepów |
| Malavida | nie | Discord 356.11 z 4.12, trzy tygodnie w tyle | – |
| Softpedia | dawniej | Discord 174.16, nieaktualna | – |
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
