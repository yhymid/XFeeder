# Programy, pakiety, modele i mody: nowe wersje

[← Spis](README.pl.md) · [English](software.md)

Nowe wersje rzeczy, które nie mają własnego feedu. Wystarczy adres strony, taki jak w przeglądarce: XFeeder (gałąź Beta od 43974f7) wie, gdzie rejestr trzyma dane, i pyta tylko o nie. Każdy adres to jedno małe zapytanie (0,1-130 KB) do publicznego API rejestru, pod własną nazwą XFeedera. Pierwsze sprawdzenie zapamiętuje obecną wersję, następna jest postem: „mesa 1:26.3.3-1”.

Sprawdzone **2026-12-23** przez `xfeeder preview`: 101 adresów, z każdego przyszły wpisy. To przykłady; ten sam rodzaj adresu działa dla każdego innego pakietu, konta albo moda. Wersje nie zmieniają się co minutę: wystarczy osobny kanał z `"TimeChecker": 60`.

## Arch Linux

Wersja w repozytoriach samego Archa, na których opiera się CachyOS i inne systemy z rodziny Archa. Kategoria `Rebuild` oznacza wersję zbudowaną tylko jeszcze raz: `"Filters": { "Exclude": ["/^Rebuild$/"], "Fields": ["categories"] }`. Pakiet przeniesiony do innego repozytorium (wine: `multilib` → `extra`) trzeba podać pod nowym adresem.

| Nazwa | Adres | 23.12.2026 |
|---|---|---|
| mesa | https://archlinux.org/packages/extra/x86_64/mesa/ | mesa 1:26.3.3-1 |
| linux | https://archlinux.org/packages/core/x86_64/linux/ | linux 7.3.9.arch1-1 |
| linux-zen | https://archlinux.org/packages/extra/x86_64/linux-zen/ | linux-zen 7.3.9.zen1-1 |
| linux-firmware | https://archlinux.org/packages/core/any/linux-firmware/ | linux-firmware 20261124-1 |
| nvidia-open | https://archlinux.org/packages/extra/x86_64/nvidia-open/ | nvidia-open 620.85.02-4 |
| hyprland | https://archlinux.org/packages/extra/x86_64/hyprland/ | hyprland 0.57.2-5 |
| gamescope | https://archlinux.org/packages/extra/x86_64/gamescope/ | gamescope 3.17.4-1 |
| mangohud | https://archlinux.org/packages/extra/x86_64/mangohud/ | mangohud 0.8.4-1 |
| gamemode | https://archlinux.org/packages/extra/x86_64/gamemode/ | gamemode 1.8.2-3 |
| steam | https://archlinux.org/packages/multilib/x86_64/steam/ | steam 1.0.0.87-3 |
| wine | https://archlinux.org/packages/extra/x86_64/wine/ | wine 11.23-1 |
| wine-staging | https://archlinux.org/packages/extra/x86_64/wine-staging/ | wine-staging 11.23-1 |
| pipewire | https://archlinux.org/packages/extra/x86_64/pipewire/ | pipewire 1:1.6.12-1 |
| wireplumber | https://archlinux.org/packages/extra/x86_64/wireplumber/ | wireplumber 0.5.21-1 |
| discord | https://archlinux.org/packages/extra/x86_64/discord/ | discord 1:1.0.177-1 |
| kitty | https://archlinux.org/packages/extra/x86_64/kitty/ | kitty 0.51.1-1 |
| audacious | https://archlinux.org/packages/extra/x86_64/audacious/ | audacious 4.6.2-1 |
| plasma-desktop | https://archlinux.org/packages/extra/x86_64/plasma-desktop/ | plasma-desktop 6.8.4-1 |
| rust | https://archlinux.org/packages/extra/x86_64/rust/ | rust 1:1.100.1-2 |
| gtk4 | https://archlinux.org/packages/extra/x86_64/gtk4/ | gtk4 1:4.24.2-1 |

## AUR

Jeden pakiet: `https://aur.archlinux.org/packages/yay`. Kilka, a najwyżej około stu, mieści się w jednym zapytaniu:

| Nazwa | Adres | 23.12.2026 |
|---|---|---|
| kilka naraz | https://aur.archlinux.org/rpc/v5/info?arg[]=proton-ge-custom-bin&arg[]=protonup-qt&arg[]=heroic-games-launcher-bin&arg[]=discord-canary&arg[]=vesktop-bin&arg[]=brave-bin&arg[]=visual-studio-code-bin&arg[]=google-chrome&arg[]=spotify&arg[]=yay&arg[]=paru | proton-ge-custom-bin 1:GE_Proton11_19-1, protonup-qt 2.16.0-1, heroic-games-launcher-bin 2.22.4-1, … |

## Flathub

Programy jako Flatpaki. Post ma opis wydania, jeśli autor programu go pisze.

| Nazwa | Adres | 23.12.2026 |
|---|---|---|
| Discord | https://flathub.org/apps/com.discordapp.Discord | Discord 1.0.177 |
| Steam | https://flathub.org/apps/com.valvesoftware.Steam | Steam 1.0.0.87 |
| Heroic | https://flathub.org/apps/com.heroicgameslauncher.hgl | Heroic v2.22.4 |
| Lutris | https://flathub.org/apps/net.lutris.Lutris | Lutris 0.5.23 |
| Bottles | https://flathub.org/apps/com.usebottles.bottles | Bottles 67.12 |
| ProtonUp-Qt | https://flathub.org/apps/net.davidotek.pupgui2 | ProtonUp-Qt 2.16.0 |
| Protontricks | https://flathub.org/apps/com.github.Matoking.protontricks | Protontricks 1.15.2 |
| OBS Studio | https://flathub.org/apps/com.obsproject.Studio | OBS Studio 33.0.3 |
| Prism Launcher | https://flathub.org/apps/org.prismlauncher.PrismLauncher | Prism Launcher 12.0.0 |
| Firefox | https://flathub.org/apps/org.mozilla.firefox | Firefox 162.0.2 |
| VLC | https://flathub.org/apps/org.videolan.VLC | VLC 3.0.24 |
| Kdenlive | https://flathub.org/apps/org.kde.kdenlive | Kdenlive 26.12.0 |

## npm

To, co daje `npm install` (`latest`), bez beta i canary. npm nie podaje daty, więc post jej nie ma.

| Nazwa | Adres | 23.12.2026 |
|---|---|---|
| Claude Code | https://www.npmjs.com/package/@anthropic-ai/claude-code | claude-code 2.1.357 |
| Codex | https://www.npmjs.com/package/@openai/codex | codex 0.180.0 |
| Gemini CLI | https://www.npmjs.com/package/@google/gemini-cli | gemini-cli 0.74.1 |
| OpenCode | https://www.npmjs.com/package/opencode-ai | opencode-ai 1.19.6 |
| TypeScript | https://www.npmjs.com/package/typescript | typescript 7.1.2 |
| Vite | https://www.npmjs.com/package/vite | vite 8.4.5 |
| discord.js | https://www.npmjs.com/package/discord.js | discord.js 14.28.1 |

## crates.io

Oficjalny feed każdego crate'a, dziesięć ostatnich wersji.

| Nazwa | Adres | 23.12.2026 |
|---|---|---|
| tokio | https://crates.io/crates/tokio | tokio v1.55.0 |
| axum | https://crates.io/crates/axum | axum v0.8.9 |
| reqwest | https://crates.io/crates/reqwest | reqwest v0.13.5 |
| rustls | https://crates.io/crates/rustls | rustls v0.24.0-dev.4 |
| serde_json | https://crates.io/crates/serde_json | serde_json v1.0.157 |
| quick-xml | https://crates.io/crates/quick-xml | quick-xml v0.43.0 |
| scraper | https://crates.io/crates/scraper | scraper v0.29.0 |
| regex | https://crates.io/crates/regex | regex v1.13.2 |
| gtk4 | https://crates.io/crates/gtk4 | gtk4 v0.11.5 |
| relm4 | https://crates.io/crates/relm4 | relm4 v0.11.0 |
| ratatui | https://crates.io/crates/ratatui | ratatui v0.30.2 |
| bevy | https://crates.io/crates/bevy | bevy v0.20.1 |

## PyPI

Oficjalny feed każdego projektu, także wersje próbne (yt-dlp ma jedną dziennie).

| Nazwa | Adres | 23.12.2026 |
|---|---|---|
| yt-dlp | https://pypi.org/project/yt-dlp/ | yt-dlp 2026.12.22.232701.dev0 |
| scrapling | https://pypi.org/project/scrapling/ | scrapling 0.5.4 |
| uv | https://pypi.org/project/uv/ | uv 0.14.0 |
| ruff | https://pypi.org/project/ruff/ | ruff 0.17.8 |
| discord.py | https://pypi.org/project/discord.py/ | discord.py 2.7.1 |
| torch | https://pypi.org/project/torch/ | torch 2.16.0 |
| transformers | https://pypi.org/project/transformers/ | transformers 5.27.1 |

## Języki, systemy, bazy: endoflife.date

Najnowsza wersja każdej linii, która wciąż dostaje aktualizacje, dla około 400 produktów: [lista](https://endoflife.date/). `LTS` jest kategorią.

| Nazwa | Adres | 23.12.2026 |
|---|---|---|
| Linux kernel | https://endoflife.date/linux | Linux Kernel 7.4 |
| Rust | https://endoflife.date/rust | Rust 1.100.1 |
| Python | https://endoflife.date/python | Python 3.15.3 |
| Node.js | https://endoflife.date/nodejs | Node.js 26.15.1 |
| PostgreSQL | https://endoflife.date/postgresql | PostgreSQL 19.0 |
| Docker Engine | https://endoflife.date/docker-engine | Docker Engine 29.10.2 |
| Ubuntu | https://endoflife.date/ubuntu | Ubuntu 26.10 |
| Debian | https://endoflife.date/debian | Debian 13.8 |
| Blender | https://endoflife.date/blender | Blender 5.3.1 |
| Godot | https://endoflife.date/godot | Godot 4.8 |
| NVIDIA driver | https://endoflife.date/nvidia | NVIDIA Driver 620.70.10 |

## Nowe modele AI: Hugging Face

Modele, które konto wystawia, często przed zapowiedzią. Premiera to kilkanaście wariantów naraz; same modele: `"Filters": { "Exclude": ["/^(quantized|finetune|adapter|merge)$/"], "Fields": ["categories"] }`.

| Nazwa | Adres | 23.12.2026 |
|---|---|---|
| Qwen | https://huggingface.co/Qwen | Qwen4-35B-A3B-FP8 |
| DeepSeek | https://huggingface.co/deepseek-ai | DeepSeek-V4.1-Flash-1214 |
| Meta Llama | https://huggingface.co/meta-llama | Llama-Prompt-Guard-2-86M (28.04.2025, od tego czasu nic) |
| Mistral AI | https://huggingface.co/mistralai | NemoChonk-Nano-95B-A7B-Preview |
| Google | https://huggingface.co/google | gmr-v4 |
| OpenAI | https://huggingface.co/openai | privacy-filter |
| Moonshot AI (Kimi) | https://huggingface.co/moonshotai | Kimi-K3.1-Pro |
| Z.ai (GLM) | https://huggingface.co/zai-org | GLM-5.4-BF16 |
| MiniMax | https://huggingface.co/MiniMaxAI | MiniMax-H3-Image-PE |
| NVIDIA | https://huggingface.co/nvidia | NVIDIA-Nemotron-Labs-Dory2.0-4B-GGUF |
| Microsoft | https://huggingface.co/microsoft | moge-2-vitb-normal |
| Black Forest Labs (FLUX) | https://huggingface.co/black-forest-labs | flung-8b |
| Tencent | https://huggingface.co/tencent | Qwen4-35B-A3B-DSpine2-b8 |
| Bielik (SpeakLeash) | https://huggingface.co/speakleash | Bielik-1.5B-v3.0-Instruct-LiteRT-LM |
| CYFRAGOVPL (PLLuM) | https://huggingface.co/CYFRAGOVPL | Llama-PLLuM-8B-chat-2512 (2.02.2026, od tego czasu nic) |

## Dodatki Firefoksa

Z opisem wersji, jeśli autor go pisze.

| Nazwa | Adres | 23.12.2026 |
|---|---|---|
| uBlock Origin | https://addons.mozilla.org/firefox/addon/ublock-origin/ | uBlock Origin 1.78.2 |
| SponsorBlock | https://addons.mozilla.org/firefox/addon/sponsorblock/ | SponsorBlock - Skip Sponsorships on YouTube 6.1.7 |
| Dark Reader | https://addons.mozilla.org/firefox/addon/darkreader/ | Dark Reader 4.9.138 |
| Bitwarden | https://addons.mozilla.org/firefox/addon/bitwarden-password-manager/ | Bitwarden Password Manager 2026.11.2 |
| Violentmonkey | https://addons.mozilla.org/firefox/addon/violentmonkey/ | Violentmonkey 2.50.0 |

## Mody do Minecrafta: Modrinth

Każdy loader i wersja gry to osobny plik. Jeden loader: `"Filters": { "Include": ["fabric"], "Fields": ["categories"] }`.

| Nazwa | Adres | 23.12.2026 |
|---|---|---|
| Sodium | https://modrinth.com/mod/sodium | Sodium 0.9.4 for Fabric 26.4 |
| Iris | https://modrinth.com/mod/iris | Iris 1.12.5 for NeoForge 26.4.1 |
| Fabric API | https://modrinth.com/mod/fabric-api | [26.4.1] Fabric API 0.170.1+26.4.1 |
| Lithium | https://modrinth.com/mod/lithium | Lithium 0.27.1 for Neoforge |
| Simple Voice Chat | https://modrinth.com/plugin/simple-voice-chat | Simple Voice Chat 2.6.28+26.4.1 |

## Mody do wielu gier: GameBanana

Mody wyróżnione przez redakcję, do jednej gry: numer jest w adresie strony gry (`gamebanana.com/games/20948`).

| Nazwa | Adres | 1.01.2027 |
|---|---|---|
| Deadlock | https://api.gamebanana.com/Rss/Featured?gameid=20948 | Abrams - New Vision / Animation Overhaul |

`…/Rss/New?gameid=20948` ma każdy nowy mod: 83 dziennie do Deadlocka.

## Rozszerzenia edytorów: Open VSX

Rejestr VSCodium, Cursora i innych. Wersje próbne mają kategorię `Pre-release` (rust-analyzer: jedna dziennie).

| Nazwa | Adres | 23.12.2026 |
|---|---|---|
| rust-analyzer | https://open-vsx.org/extension/rust-lang/rust-analyzer | rust-analyzer 0.4.3164 |
| Even Better TOML | https://open-vsx.org/extension/tamasfe/even-better-toml | Even Better TOML 0.21.2 |

## App Store

Aplikacje na iPhone'a i iPada, z „Co nowego”. Kilka w jednym zapytaniu: `https://itunes.apple.com/lookup?id=985746746,495369748&country=pl`.

| Nazwa | Adres | 23.12.2026 |
|---|---|---|
| Discord | https://apps.apple.com/pl/app/discord/id985746746 | Discord – Talk, Play, Hang Out 359.1 |
| Steam Mobile | https://apps.apple.com/pl/app/steam-mobile/id495369748 | Steam Mobile 3.10.14 |
| Claude | https://apps.apple.com/pl/app/claude-by-anthropic/id6473753684 | Claude by Anthropic 1.261221.51 |

## Warsztat Steam

Aktualizacje moda albo mapy, z informacji o zmianach. W poście jest nazwa gry. Strona Społeczności Steam przyjmuje ograniczoną liczbę zapytań: raczej kilkadziesiąt przedmiotów w dłuższych odstępach niż setki.

| Nazwa | Adres | 23.12.2026 |
|---|---|---|
| Harmony (RimWorld) | https://steamcommunity.com/sharedfiles/filedetails/?id=2009463077 | Harmony: 12.12.2026 |

## Inne adresy, które wystarczą

Strony, których feed wynika z adresu (nie trzeba go szukać): gra na Steamie (`https://store.steampowered.com/app/730/`), grupa na Steamie, GitHub (`…/releases`, `…/tags`, `…/commits/main`), GitLab na dowolnej stronie (`https://gitlab.com/inkscape/inkscape/-/releases`, `https://gitlab.gnome.org/GNOME/gimp/-/releases`, także `/-/tags`, `/-/commits/<gałąź>` i `/-/issues`; od Bety 74d36c7), RubyGems, NuGet, Packagist, tag na Stack Overflow i dev.to, lista na arXiv, grupa na Pepper.pl, projekt na Kickstarterze, podcast w Apple Podcasts, muzyk na SoundCloud. Kategoria albo tag bloga prowadzi do feedu tej kategorii, dział forum do feedu działu.
