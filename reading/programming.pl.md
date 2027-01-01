# Programowanie, AI, tworzenie gier

[← Spis](../README.pl.md) · [English](programming.md)

Rust, inżynieria oprogramowania, sztuczna inteligencja, tworzenie gier i sieć WWW, po angielsku. Dzienniki zmian samych twórców (Claude, OpenAI, Cursor, Unreal, Unity, Godot i inne) są w [ai.pl.md](../ai.pl.md) i [game-dev.pl.md](../game-dev.pl.md).

Inne strony tego działu: [Polskie strony](polish.pl.md) · [Technologia](tech.pl.md) · [Gry i przeceny](games-deals.pl.md) · [Nauka i ciekawostki](curiosities.pl.md) · [YouTube](youtube.pl.md) · [Czas wolny](leisure.pl.md).

Sprawdzone **23.12.2026** wersją Beta 9dd0a9d: 70 feedów, po dwa wpisy z każdego przeszły całą drogę do gotowego posta (wysłanego do atrapy Discorda). **1.01.2027** doszedł jeszcze jeden, obejrzany jako post wersji Beta f0459bc.

- ⭐: od tych warto zacząć.
- **Wpisy**: jak często strona pisała przez ostatnie cztery tygodnie (albo przez czas, który obejmuje jej feed).
- **Kanał**: ustawienia kanału, z którymi posty są całe. `FullText` bierze tekst ze strony artykułu, gdy feed ma sam tytuł, jedno zdanie albo początek artykułu („[…]”), a `OgImage` jej obrazek. Oba nie ruszają wpisów, które mają własne, więc można je włączyć dla całego kanału.
- Feed działa w XFeederze bez niczego więcej, chyba że uwaga pod tabelami mówi inaczej.

## Rust

| | Źródło | Feed | Wpisy | Kanał | O czym |
|---|---|---|---|---|---|
| ⭐ | This Week in Rust | https://this-week-in-rust.org/rss.xml | 1 w tygodniu | — | Wszystko z tygodnia: artykuły, biblioteki, zmiany |
| ⭐ | Rust Blog | https://blog.rust-lang.org/feed.xml | 1 w tygodniu | — | Wydania i ogłoszenia |
|  | Inside Rust | https://blog.rust-lang.org/inside-rust/feed.xml | 4 w miesiącu | — | Praca zespołów Rusta |
| ⭐ | corrode | https://corrode.dev/rss.xml | 2 w miesiącu | — | Rust na produkcji: wzorce, wywiady |
| ⭐ | matklad | https://matklad.github.io/feed.xml | 2 w miesiącu | — | Projektowanie programów, od autora rust-analyzera |
| ⭐ | Nicholas Nethercote | https://nnethercote.github.io/feed.xml | 1 w miesiącu | — | Przyspieszanie kompilatora (i twojego kodu) |
|  | Baby Steps (Niko Matsakis) | https://smallcultfollowing.com/babysteps/atom.xml | 2 w miesiącu | — | Dokąd zmierza język |
|  | sunshowers | https://sunshowers.io/index.xml | rzadko | `OgImage` | Testy, async, cargo-nextest |
|  | BurntSushi | https://burntsushi.net/index.xml | rzadko | — | Wyrażenia regularne, daty, ripgrep |
|  | seanmonstar | https://seanmonstar.com/rss/ | 3 w miesiącu | — | hyper i reqwest, pisze ich autor (dodane 2026-12-26) |
|  | Kobzol | https://kobzol.github.io/feed.xml | rzadko | — | Szybkość kompilatora i infrastruktura Rusta |
|  | David Lattimore | https://davidlattimore.github.io/feed.xml | rzadko | — | Linker wild, szybkość budowania |
|  | Yoshua Wuyts | https://blog.yoshuawuyts.com/rss.xml | 1 w miesiącu | — | Async i system typów |
|  | Oxide | https://oxide.computer/blog/feed | 1 w miesiącu | `OgImage` | Serwery pisane w Ruscie |
|  | Bevy | https://bevy.org/atom.xml | rzadko | — | Wiadomości silnika gier |
|  | Servo | https://servo.org/blog/feed.xml | 1 w miesiącu | — | Silnik przeglądarki, miesiąc po miesiącu |
|  | Redox OS | https://www.redox-os.org/index.xml | 2 w miesiącu | `OgImage` | System operacyjny w Ruscie |
|  | Zed | https://zed.dev/blog.rss | 2 w miesiącu | `FullText`, `OgImage` | Edytor i jego technika |
|  | Rust Foundation | https://rustfoundation.org/feed/ | 1 w tygodniu | `OgImage` | Wiadomości fundacji, bezpieczeństwo bibliotek |
|  | The Embedded Rustacean | https://rss.beehiiv.com/feeds/LyzGmG4pKl.xml | 2 w miesiącu | — | Rust na mikrokontrolerach, newsletter |
| ⭐ | RustSec | https://rustsec.org/feed.xml | 4 dziennie | — | Podatności w bibliotekach |

## Inżynieria oprogramowania

| | Źródło | Feed | Wpisy | Kanał | O czym |
|---|---|---|---|---|---|
| ⭐ | Simon Willison | https://simonwillison.net/atom/everything/ | 4 dziennie | `OgImage` | Narzędzia AI w praktyce, SQLite, codzienne notatki |
| ⭐ | Julia Evans | https://jvns.ca/atom.xml | rzadko | `OgImage` | Jak to działa: DNS, Git, terminal |
| ⭐ | The Old New Thing | https://devblogs.microsoft.com/oldnewthing/feed/ | 5 w tygodniu | — | Dlaczego Windows jest taki, jaki jest, prawie codziennie |
| ⭐ | Ken Shirriff | https://www.righto.com/feeds/posts/default | 2 w miesiącu | — | Stare układy pod mikroskopem |
| ⭐ | Fabien Sanglard | https://fabiensanglard.net/rss.xml | 1 w miesiącu | `FullText`, `OgImage` | Jak działały stare gry i konsole |
| ⭐ | Cloudflare | https://blog.cloudflare.com/rss/ | 7 w tygodniu | — | Sieć od środka, opisy awarii |
| ⭐ | Computer Things (Hillel Wayne) | https://buttondown.com/hillelwayne/rss | 2 w miesiącu | — | Historia i teoria programowania w krótkich listach |
|  | Discord | https://discord.com/blog/rss.xml | 1 w tygodniu | `FullText` | Nowości i inżynieria Discorda |
|  | Discord: zmiany dla programistów | https://docs.discord.com/developers/change-log/rss.xml | 2 w tygodniu | — | Co boty i webhooki umieją od dziś (tam ogłoszono rozwijane części posta) |
|  | Tailscale | https://tailscale.com/blog/index.xml | 2 w tygodniu | `FullText` | Sieci, VPN, narzędzia |
|  | Fly.io | https://fly.io/blog/feed.xml | 3 w miesiącu | — | Serwery blisko użytkowników, piaskownice |
|  | GitHub Blog | https://blog.github.com/feed/ | 5 w tygodniu | `OgImage` | Jak zbudowany jest GitHub, bezpieczeństwo, AI, open source |
|  | Meta Engineering | https://engineering.fb.com/feed/ | 3 w tygodniu | `OgImage` | Systemy ogromnej skali |
|  | The Pragmatic Engineer | https://newsletter.pragmaticengineer.com/feed | 3 w tygodniu | — | Jak działają firmy software'owe (część płatna) |
|  | Marc Brooker | https://brooker.co.za/blog/rss.xml | 2 w miesiącu | `OgImage` | Systemy rozproszone i bazy danych, z AWS |
|  | Murat Demirbas | https://muratbuffalo.blogspot.com/feeds/posts/default | 1 w tygodniu | `OgImage` | Omówienia prac o systemach rozproszonych |
|  | Phil Eaton | https://notes.eatonphil.com/rss.xml | 1 w tygodniu | — | Bazy danych budowane od zera |
|  | Daniel Lemire | https://lemire.me/blog/feed/ | 3 w tygodniu | — | Kod, który robi więcej w jednym takcie, z pomiarami |
|  | Dan Luu | https://danluu.com/atom.xml | rzadko | — | Pomiary przeciw obiegowym opiniom |
|  | Computer Enhance | https://www.computerenhance.com/feed | 1 w tygodniu | — | Programowanie z myślą o wydajności (Casey Muratori, część płatna) |
|  | Drew DeVault | https://drewdevault.com/blog/index.xml | 1 w miesiącu | — | Wolne oprogramowanie, kompilatory, opinie |
|  | xeiaso.net | https://xeiaso.net/blog.rss | 1 w tygodniu | `OgImage` | Anubis, NixOS, AI, pisanie |
|  | Terence Eden | https://shkspr.mobi/blog/feed/ | 7 w tygodniu | — | Małe eksperymenty z siecią, codziennie |
|  | Eli Bendersky | https://eli.thegreenplace.net/feeds/all.atom.xml | 2 w miesiącu | `FullText` | Kompilatory, Go, matematyka |
|  | Stack Overflow Blog | https://stackoverflow.blog/feed/ | 6 w tygodniu | `FullText`, `OgImage` | Praca programistów, ankiety, wywiady |

## Sztuczna inteligencja

| | Źródło | Feed | Wpisy | Kanał | O czym |
|---|---|---|---|---|---|
| ⭐ | Latent Space | https://latent.space/feed | 10 w tygodniu | — | Wiadomości dla budujących na modelach |
| ⭐ | Import AI | https://importai.substack.com/feed | 1 w tygodniu | — | Badania tygodnia z komentarzem |
| ⭐ | Ahead of AI | https://magazine.sebastianraschka.com/feed | 1 w tygodniu | — | Jak zbudowane są modele językowe, z rysunkami |
|  | Interconnects | https://www.interconnects.ai/feed | 2 w tygodniu | — | Otwarte modele i trenowanie |
|  | One Useful Thing | https://www.oneusefulthing.org/feed | 2 w miesiącu | — | AI w pracy i szkole (Ethan Mollick) |
|  | Hugging Face | https://huggingface.co/blog/feed.xml | 8 w tygodniu | `FullText`, `OgImage` | Otwarte modele, biblioteki, poradniki |
|  | Google DeepMind | https://deepmind.google/blog/rss.xml | 3 w tygodniu | `FullText`, `OgImage` | Ogłoszenia modeli Google |
|  | Google Research | https://research.google/blog/rss/ | 3 w tygodniu | `FullText` | Badania wyjaśnione przez autorów |
|  | Ollama | https://ollama.com/blog/rss.xml | 2 w miesiącu | `FullText`, `OgImage` | Lokalne modele: nowe funkcje |

## Tworzenie gier i grafika

| | Źródło | Feed | Wpisy | Kanał | O czym |
|---|---|---|---|---|---|
| ⭐ | GameDiscoverCo | https://newsletter.gamediscover.co/feed | 2 w tygodniu | — | Jak gracze znajdują gry, z liczbami ze Steama |
| ⭐ | How To Market A Game | https://howtomarketagame.com/feed/ | 2 w miesiącu | — | Sprzedaż gry niezależnej na Steam |
| ⭐ | Graphics Programming weekly | https://www.jendrikillner.com/index.xml | 1 w tygodniu | — | Wszystkie artykuły o grafice z tygodnia |
| ⭐ | Factorio: Friday Facts | https://www.factorio.com/blog/rss | 1 w miesiącu | — | Jak dopieszcza się grę, od jej autorów |
|  | GameFromScratch | https://gamefromscratch.com/feed/ | 5 w tygodniu | `FullText`, `OgImage` | Silniki, zasoby w promocji, narzędzia |
|  | Game Developer | https://www.gamedeveloper.com/rss.xml | 2 dziennie | `FullText` | Branża: zwolnienia, sprzedaż, podsumowania |
|  | 80 Level | https://80.lv/feed | 20 dziennie | `FullText` | Grafika 3D i technika gier, dużo wpisów |
|  | Steamworks | https://store.steampowered.com/feeds/news/group/4145017/ | 1 w tygodniu | — | Ogłoszenia Valve dla twórców |
|  | NVIDIA Developer | https://developer.nvidia.com/blog/feed | 9 w tygodniu | `FullText` | Grafika, AI, symulacje |
|  | GPUOpen | https://gpuopen.com/feed.xml | 2 w tygodniu | `FullText` | Biblioteki AMD: FSR, narzędzia |
|  | DirectX | https://devblogs.microsoft.com/directx/feed/ | 1 w tygodniu | `OgImage` | Agility SDK, nowe funkcje |
|  | Khronos | https://www.khronos.org/feeds/news_feed | 1 w tygodniu | — | Vulkan, OpenXR, glTF |
|  | Dolphin | https://dolphin-emu.org/blog/feeds/ | rzadko | — | Raporty emulatora: małe arcydzieła |
|  | PCSX2 | https://pcsx2.net/blog/rss.xml | rzadko | — | Emulator PlayStation 2 |

## Sieć WWW

| | Źródło | Feed | Wpisy | Kanał | O czym |
|---|---|---|---|---|---|
|  | web.dev | https://web.dev/static/blog/feed.xml | 2 w miesiącu | `FullText`, `OgImage` | Nowe funkcje przeglądarek |
|  | Chrome for Developers | https://developer.chrome.com/static/blog/feed.xml | 2 w tygodniu | `FullText`, `OgImage` | Co nowego w Chrome |
|  | WebKit | https://webkit.org/feed/ | 1 w tygodniu | `OgImage` | Co nowego w Safari |

## Uwagi

- **Daniel Lemire** odrzuca nazwę przeglądarki (HTTP 520), a odpowiada na własną nazwę XFeedera (`Settings.HonestUserAgent`, w Becie domyślnie włączone).
- **RustSec** w tygodniu sprawdzenia dał 30 ostrzeżeń. Tylko twoje biblioteki: `"Filters": { "Include": ["tokio", "/\\bserde\\b/"], "Fields": ["title"] }`.
- **Dan Luu, Phil Eaton, corrode, Baby Steps, This Week in GNOME** wysyłają za każdym razem całą historię (3 do 8 MB). XFeeder najpierw pyta, czy coś się zmieniło, więc liczy się to tylko wtedy albo na łączu z limitem.
- **GitHub Blog**: feedy jego działów (`/engineering/feed/`) prowadzą do całego bloga, odkąd przeniósł się na blog.github.com (grudzień 2026). Jeden dział: `"Filters": { "Include": ["engineering"], "Fields": ["categories"] }`.
- Wydania projektu na GitHubie: `https://github.com/<właściciel>/<repozytorium>/releases.atom`.

## Gotowe do wklejenia: te z ⭐

Adresy webhooków idą do `.env`; kanał, którego nie chcesz, po prostu usuń.

```json
{
  "channels": {
    "rust": {
      "Webhook": "${DISCORD_WEBHOOK_RUST}",
      "RSS": [
        "https://this-week-in-rust.org/rss.xml",
        "https://blog.rust-lang.org/feed.xml",
        "https://corrode.dev/rss.xml",
        "https://matklad.github.io/feed.xml",
        "https://nnethercote.github.io/feed.xml",
        "https://rustsec.org/feed.xml"
      ]
    },
    "engineering": {
      "Webhook": "${DISCORD_WEBHOOK_ENGINEERING}",
      "RSS": [
        "https://simonwillison.net/atom/everything/",
        "https://jvns.ca/atom.xml",
        "https://devblogs.microsoft.com/oldnewthing/feed/",
        "https://www.righto.com/feeds/posts/default",
        "https://fabiensanglard.net/rss.xml",
        "https://blog.cloudflare.com/rss/",
        "https://buttondown.com/hillelwayne/rss"
      ],
      "FullText": true,
      "OgImage": true
    },
    "ai": {
      "Webhook": "${DISCORD_WEBHOOK_AI}",
      "RSS": [
        "https://latent.space/feed",
        "https://importai.substack.com/feed",
        "https://magazine.sebastianraschka.com/feed"
      ]
    },
    "game-dev": {
      "Webhook": "${DISCORD_WEBHOOK_GAME_DEV}",
      "RSS": [
        "https://newsletter.gamediscover.co/feed",
        "https://howtomarketagame.com/feed/",
        "https://www.jendrikillner.com/index.xml",
        "https://www.factorio.com/blog/rss"
      ]
    }
  }
}
```

Ile to wpisów: Rust: około 5 dziennie, Inżynieria oprogramowania: około 6 dziennie, Sztuczna inteligencja: około 12 w tygodniu, Tworzenie gier i grafika: około 3 w tygodniu.

## Sprawdzone i pominięte

| Strona | Powód (23.12.2026) |
|---|---|
| Netflix TechBlog, RPCS3 | 403 z maszyny w chmurze pod obiema nazwami; z twojej mogą działać |
| rachelbythebay, Brendan Gregg, Aras Pranckevičius | nie odpowiadają tej maszynie w chmurze; z twojej mogą działać |
| Chris's Wiki | sieciom chmurowym celowo daje jeden stary wpis |
| Bartosz Ciechanowski | najlepsze interaktywne wyjaśnienia, jakie są; ostatnie z grudnia 2024: https://ciechanow.ski/atom.xml |
| fasterthanli.me, without.boats, Raph Levien, Mara Bos, Cliffle, Faultlore, Luca Palmieri, This Week in Bevy, Random ASCII, Lil'Log | warto przeczytać wstecz, bez nowych wpisów od 6 miesięcy do 3 lat |
| MDN blog, Mozilla Hacks | bez nowych wpisów od 4 do 6 miesięcy |
| dystroy (`https://dystroy.org/blog/atom.xml`), Alice Ryhl (`https://ryhl.io/rss.xml`), Jack Wrenn (`https://jack.wrenn.fyi/atom.xml`) | feedy działają, ale nic w nich nowego od 5, 13 i 9 miesięcy |
