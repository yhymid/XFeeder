# Programs, packages, models and mods: new versions

[← Index](README.md) · [Polski](software.pl.md)

New versions of things that have no feed of their own. The address of the page is enough, as the browser shows it: XFeeder (the Beta branch since 43974f7) knows where the registry keeps the data and asks only for that. Each address is one small request (0.1-130 KB) to the registry's public API, under XFeeder's own name. The first check notes the current version, the next one is a post: "mesa 1:26.3.3-1".

Checked **2026-12-23** with `xfeeder preview`: 101 addresses, and each gave entries. They are examples; the same kind of address works for any other package, account or mod. Versions do not change by the minute: a channel of its own with `"TimeChecker": 60` is plenty.

## Arch Linux

The version in Arch's own repositories, which is what CachyOS and other Arch-based systems build on. The category `Rebuild` marks a version that was only built again: `"Filters": { "Exclude": ["/^Rebuild$/"], "Fields": ["categories"] }`. A package that moves to another repository (wine: `multilib` → `extra`) needs its new address.

| Name | Address | On 2026-12-23 |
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

One package: `https://aur.archlinux.org/packages/yay`. Several share one request, about a hundred at most:

| Name | Address | On 2026-12-23 |
|---|---|---|
| several at once | https://aur.archlinux.org/rpc/v5/info?arg[]=proton-ge-custom-bin&arg[]=protonup-qt&arg[]=heroic-games-launcher-bin&arg[]=discord-canary&arg[]=vesktop-bin&arg[]=brave-bin&arg[]=visual-studio-code-bin&arg[]=google-chrome&arg[]=spotify&arg[]=yay&arg[]=paru | proton-ge-custom-bin 1:GE_Proton11_19-1, protonup-qt 2.16.0-1, heroic-games-launcher-bin 2.22.4-1, … |

## Flathub

Programs as Flatpaks. A post has the notes of the release where the program's author writes them.

| Name | Address | On 2026-12-23 |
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

What `npm install` gives (`latest`), no beta or canary. npm does not say when: the post has no date.

| Name | Address | On 2026-12-23 |
|---|---|---|
| Claude Code | https://www.npmjs.com/package/@anthropic-ai/claude-code | claude-code 2.1.357 |
| Codex | https://www.npmjs.com/package/@openai/codex | codex 0.180.0 |
| Gemini CLI | https://www.npmjs.com/package/@google/gemini-cli | gemini-cli 0.74.1 |
| OpenCode | https://www.npmjs.com/package/opencode-ai | opencode-ai 1.19.6 |
| TypeScript | https://www.npmjs.com/package/typescript | typescript 7.1.2 |
| Vite | https://www.npmjs.com/package/vite | vite 8.4.5 |
| discord.js | https://www.npmjs.com/package/discord.js | discord.js 14.28.1 |

## crates.io

The official feed of each crate, last ten versions.

| Name | Address | On 2026-12-23 |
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

The official feed of each project, pre-releases too (yt-dlp has one a day).

| Name | Address | On 2026-12-23 |
|---|---|---|
| yt-dlp | https://pypi.org/project/yt-dlp/ | yt-dlp 2026.12.22.232701.dev0 |
| scrapling | https://pypi.org/project/scrapling/ | scrapling 0.5.4 |
| uv | https://pypi.org/project/uv/ | uv 0.14.0 |
| ruff | https://pypi.org/project/ruff/ | ruff 0.17.8 |
| discord.py | https://pypi.org/project/discord.py/ | discord.py 2.7.1 |
| torch | https://pypi.org/project/torch/ | torch 2.16.0 |
| transformers | https://pypi.org/project/transformers/ | transformers 5.27.1 |

## Languages, systems, databases: endoflife.date

The newest version of every line that still gets updates, for some 400 products: [the list](https://endoflife.date/). `LTS` is a category.

| Name | Address | On 2026-12-23 |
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

## New AI models: Hugging Face

The models an account puts online, often before the announcement. A release brings a dozen variants at once; only the models themselves: `"Filters": { "Exclude": ["/^(quantized|finetune|adapter|merge)$/"], "Fields": ["categories"] }`.

| Name | Address | On 2026-12-23 |
|---|---|---|
| Qwen | https://huggingface.co/Qwen | Qwen4-35B-A3B-FP8 |
| DeepSeek | https://huggingface.co/deepseek-ai | DeepSeek-V4.1-Flash-1214 |
| Meta Llama | https://huggingface.co/meta-llama | Llama-Prompt-Guard-2-86M (2025-04-28, nothing since) |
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
| CYFRAGOVPL (PLLuM) | https://huggingface.co/CYFRAGOVPL | Llama-PLLuM-8B-chat-2512 (2026-02-02, nothing since) |

## Firefox add-ons

With the notes of the version, if its author writes them.

| Name | Address | On 2026-12-23 |
|---|---|---|
| uBlock Origin | https://addons.mozilla.org/firefox/addon/ublock-origin/ | uBlock Origin 1.78.2 |
| SponsorBlock | https://addons.mozilla.org/firefox/addon/sponsorblock/ | SponsorBlock - Skip Sponsorships on YouTube 6.1.7 |
| Dark Reader | https://addons.mozilla.org/firefox/addon/darkreader/ | Dark Reader 4.9.138 |
| Bitwarden | https://addons.mozilla.org/firefox/addon/bitwarden-password-manager/ | Bitwarden Password Manager 2026.11.2 |
| Violentmonkey | https://addons.mozilla.org/firefox/addon/violentmonkey/ | Violentmonkey 2.50.0 |

## Minecraft mods: Modrinth

Each loader and game version is a file of its own. One loader: `"Filters": { "Include": ["fabric"], "Fields": ["categories"] }`.

| Name | Address | On 2026-12-23 |
|---|---|---|
| Sodium | https://modrinth.com/mod/sodium | Sodium 0.9.4 for Fabric 26.4 |
| Iris | https://modrinth.com/mod/iris | Iris 1.12.5 for NeoForge 26.4.1 |
| Fabric API | https://modrinth.com/mod/fabric-api | [26.4.1] Fabric API 0.170.1+26.4.1 |
| Lithium | https://modrinth.com/mod/lithium | Lithium 0.27.1 for Neoforge |
| Simple Voice Chat | https://modrinth.com/plugin/simple-voice-chat | Simple Voice Chat 2.6.28+26.4.1 |

## Mods of many games: GameBanana

The mods that the site's editors feature, for one game: the number is the one in the address of the game's page (`gamebanana.com/games/20948`).

| Name | Address | On 2027-01-01 |
|---|---|---|
| Deadlock | https://api.gamebanana.com/Rss/Featured?gameid=20948 | Abrams - New Vision / Animation Overhaul |

`…/Rss/New?gameid=20948` has every new mod: 83 a day for Deadlock.

## Editor extensions: Open VSX

The registry of VSCodium, Cursor and others. Pre-releases have a category (rust-analyzer: one a day).

| Name | Address | On 2026-12-23 |
|---|---|---|
| rust-analyzer | https://open-vsx.org/extension/rust-lang/rust-analyzer | rust-analyzer 0.4.3164 |
| Even Better TOML | https://open-vsx.org/extension/tamasfe/even-better-toml | Even Better TOML 0.21.2 |

## App Store

Apps for iPhone and iPad, with "What's New". Several in one request: `https://itunes.apple.com/lookup?id=985746746,495369748&country=pl`.

| Name | Address | On 2026-12-23 |
|---|---|---|
| Discord | https://apps.apple.com/pl/app/discord/id985746746 | Discord – Talk, Play, Hang Out 359.1 |
| Steam Mobile | https://apps.apple.com/pl/app/steam-mobile/id495369748 | Steam Mobile 3.10.14 |
| Claude | https://apps.apple.com/pl/app/claude-by-anthropic/id6473753684 | Claude by Anthropic 1.261221.51 |

## Steam Workshop

The updates of a mod or a map, from its change notes. The game's name is in the post. Steam's community site answers only so many requests: rather some dozen items at longer intervals than hundreds.

| Name | Address | On 2026-12-23 |
|---|---|---|
| Harmony (RimWorld) | https://steamcommunity.com/sharedfiles/filedetails/?id=2009463077 | Harmony: 2026-12-12 |

## Other addresses that are enough

Pages whose feed follows from the address (no need to look for it): a game on Steam (`https://store.steampowered.com/app/730/`), a Steam group, GitHub (`…/releases`, `…/tags`, `…/commits/main`), GitLab on any site (`https://gitlab.com/inkscape/inkscape/-/releases`, `https://gitlab.gnome.org/GNOME/gimp/-/releases`, also `/-/tags`, `/-/commits/<branch>` and `/-/issues`; since Beta 74d36c7), RubyGems, NuGet, Packagist, a tag on Stack Overflow or dev.to, a list on arXiv, a group on Pepper.pl, a Kickstarter project, a podcast on Apple Podcasts, a musician on SoundCloud. A blog's category or tag leads to the feed of that category, a forum's section to that of the section.
