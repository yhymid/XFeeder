# Programming, AI, making games

[← Index](../README.md) · [Polski](programming.pl.md)

Rust, software engineering, artificial intelligence, making games and the web, in English. The makers' own changelogs (Claude, OpenAI, Cursor, Unreal, Unity, Godot and others) are on [ai.md](../ai.md) and [game-dev.md](../game-dev.md).

The other pages of this section: [Polish sites](polish.md) · [Technology](tech.md) · [Games and deals](games-deals.md) · [Science and curiosities](curiosities.md) · [YouTube](youtube.md) · [Free time](leisure.md).

Checked **2026-12-23** with Beta 9dd0a9d: 70 feeds, two entries of each went all the way to the finished Discord post (sent to a stand-in for Discord). On **2027-01-01** 1 more was added, looked at as a post of Beta f0459bc.

- ⭐: worth starting with.
- **Posts**: how often the site wrote in the last four weeks (or in the time its feed covers).
- **Channel**: channel settings that make the posts whole. `FullText` takes the text of the article's page where the feed has only a title, a sentence or the beginning of the article ("[…]"), `OgImage` its picture. Both leave entries alone that have their own, so they can be on for a whole channel.
- A feed works in XFeeder with nothing else, unless a note under the tables says so.

## Rust

| | Source | Feed | Posts | Channel | About |
|---|---|---|---|---|---|
| ⭐ | This Week in Rust | https://this-week-in-rust.org/rss.xml | 1 a week | — | Everything of the week: articles, crates, changes |
| ⭐ | Rust Blog | https://blog.rust-lang.org/feed.xml | 1 a week | — | Releases and announcements |
|  | Inside Rust | https://blog.rust-lang.org/inside-rust/feed.xml | 4 a month | — | Work of the Rust teams |
| ⭐ | corrode | https://corrode.dev/rss.xml | 2 a month | — | Rust in production: patterns, interviews |
| ⭐ | matklad | https://matklad.github.io/feed.xml | 2 a month | — | Design of programs, by the author of rust-analyzer |
| ⭐ | Nicholas Nethercote | https://nnethercote.github.io/feed.xml | 1 a month | — | Making the compiler (and your code) faster |
|  | Baby Steps (Niko Matsakis) | https://smallcultfollowing.com/babysteps/atom.xml | 2 a month | — | Where the language is going |
|  | sunshowers | https://sunshowers.io/index.xml | rarely | `OgImage` | Tests, async, cargo-nextest |
|  | BurntSushi | https://burntsushi.net/index.xml | rarely | — | Regular expressions, dates, ripgrep |
|  | seanmonstar | https://seanmonstar.com/rss/ | 3 a month | — | hyper and reqwest, by their author (added 2026-12-26) |
|  | Kobzol | https://kobzol.github.io/feed.xml | rarely | — | The compiler's speed and Rust's infrastructure |
|  | David Lattimore | https://davidlattimore.github.io/feed.xml | rarely | — | The wild linker, speed of builds |
|  | Yoshua Wuyts | https://blog.yoshuawuyts.com/rss.xml | 1 a month | — | Async and the type system |
|  | Oxide | https://oxide.computer/blog/feed | 1 a month | `OgImage` | Servers written in Rust |
|  | Bevy | https://bevy.org/atom.xml | rarely | — | The game engine's news |
|  | Servo | https://servo.org/blog/feed.xml | 1 a month | — | The browser engine, month by month |
|  | Redox OS | https://www.redox-os.org/index.xml | 2 a month | `OgImage` | An operating system in Rust |
|  | Zed | https://zed.dev/blog.rss | 2 a month | `FullText`, `OgImage` | The editor and its technology |
|  | Rust Foundation | https://rustfoundation.org/feed/ | 1 a week | `OgImage` | News of the foundation, security of crates |
|  | The Embedded Rustacean | https://rss.beehiiv.com/feeds/LyzGmG4pKl.xml | 2 a month | — | Rust on microcontrollers, a newsletter |
| ⭐ | RustSec | https://rustsec.org/feed.xml | 4 a day | — | Vulnerabilities in crates |

## Engineering

| | Source | Feed | Posts | Channel | About |
|---|---|---|---|---|---|
| ⭐ | Simon Willison | https://simonwillison.net/atom/everything/ | 4 a day | `OgImage` | AI tools in practice, SQLite, daily notes |
| ⭐ | Julia Evans | https://jvns.ca/atom.xml | rarely | `OgImage` | How things work: DNS, Git, the terminal |
| ⭐ | The Old New Thing | https://devblogs.microsoft.com/oldnewthing/feed/ | 5 a week | — | Why Windows is the way it is, almost daily |
| ⭐ | Ken Shirriff | https://www.righto.com/feeds/posts/default | 2 a month | — | Old chips under a microscope |
| ⭐ | Fabien Sanglard | https://fabiensanglard.net/rss.xml | 1 a month | `FullText`, `OgImage` | How old games and consoles worked |
| ⭐ | Cloudflare | https://blog.cloudflare.com/rss/ | 7 a week | — | The network from the inside, post-mortems |
| ⭐ | Computer Things (Hillel Wayne) | https://buttondown.com/hillelwayne/rss | 2 a month | — | History and theory of programming in short letters |
|  | Discord | https://discord.com/blog/rss.xml | 1 a week | `FullText` | Discord's news and engineering |
|  | Discord: changes for developers | https://docs.discord.com/developers/change-log/rss.xml | 2 a week | — | What bots and webhooks can do since today (the parts of a post that unfold were announced there) |
|  | Tailscale | https://tailscale.com/blog/index.xml | 2 a week | `FullText` | Networks, VPN, tools |
|  | Fly.io | https://fly.io/blog/feed.xml | 3 a month | — | Servers close to users, sandboxes |
|  | GitHub Blog | https://blog.github.com/feed/ | 5 a week | `OgImage` | How GitHub is built, security, AI, open source |
|  | Meta Engineering | https://engineering.fb.com/feed/ | 3 a week | `OgImage` | Systems of a huge scale |
|  | The Pragmatic Engineer | https://newsletter.pragmaticengineer.com/feed | 3 a week | — | How software companies work (part is paid) |
|  | Marc Brooker | https://brooker.co.za/blog/rss.xml | 2 a month | `OgImage` | Distributed systems and databases, from AWS |
|  | Murat Demirbas | https://muratbuffalo.blogspot.com/feeds/posts/default | 1 a week | `OgImage` | Papers about distributed systems, read aloud |
|  | Phil Eaton | https://notes.eatonphil.com/rss.xml | 1 a week | — | Databases built from nothing |
|  | Daniel Lemire | https://lemire.me/blog/feed/ | 3 a week | — | Code that does more per cycle, measured |
|  | Dan Luu | https://danluu.com/atom.xml | rarely | — | Measurements against common opinions |
|  | Computer Enhance | https://www.computerenhance.com/feed | 1 a week | — | Performance-aware programming (Casey Muratori, part is paid) |
|  | Drew DeVault | https://drewdevault.com/blog/index.xml | 1 a month | — | Free software, compilers, opinions |
|  | xeiaso.net | https://xeiaso.net/blog.rss | 1 a week | `OgImage` | Anubis, NixOS, AI, writing |
|  | Terence Eden | https://shkspr.mobi/blog/feed/ | 7 a week | — | Small experiments with the web, daily |
|  | Eli Bendersky | https://eli.thegreenplace.net/feeds/all.atom.xml | 2 a month | `FullText` | Compilers, Go, mathematics |
|  | Stack Overflow Blog | https://stackoverflow.blog/feed/ | 6 a week | `FullText`, `OgImage` | Programmers' work, surveys, interviews |

## Artificial intelligence

| | Source | Feed | Posts | Channel | About |
|---|---|---|---|---|---|
| ⭐ | Latent Space | https://latent.space/feed | 10 a week | — | News for people who build with models |
| ⭐ | Import AI | https://importai.substack.com/feed | 1 a week | — | Research of the week with a comment |
| ⭐ | Ahead of AI | https://magazine.sebastianraschka.com/feed | 1 a week | — | How language models are built, with drawings |
|  | Interconnects | https://www.interconnects.ai/feed | 2 a week | — | Open models and training |
|  | One Useful Thing | https://www.oneusefulthing.org/feed | 2 a month | — | AI in work and school (Ethan Mollick) |
|  | Hugging Face | https://huggingface.co/blog/feed.xml | 8 a week | `FullText`, `OgImage` | Open models, libraries, guides |
|  | Google DeepMind | https://deepmind.google/blog/rss.xml | 3 a week | `FullText`, `OgImage` | Announcements of Google's models |
|  | Google Research | https://research.google/blog/rss/ | 3 a week | `FullText` | Research explained by its authors |
|  | Ollama | https://ollama.com/blog/rss.xml | 2 a month | `FullText`, `OgImage` | Local models: new features |

## Making games and graphics

| | Source | Feed | Posts | Channel | About |
|---|---|---|---|---|---|
| ⭐ | GameDiscoverCo | https://newsletter.gamediscover.co/feed | 2 a week | — | How players find games, with Steam's numbers |
| ⭐ | How To Market A Game | https://howtomarketagame.com/feed/ | 2 a month | — | Selling an indie game on Steam |
| ⭐ | Graphics Programming weekly | https://www.jendrikillner.com/index.xml | 1 a week | — | All articles about graphics of the week |
| ⭐ | Factorio: Friday Facts | https://www.factorio.com/blog/rss | 1 a month | — | How a game is polished, by its authors |
|  | GameFromScratch | https://gamefromscratch.com/feed/ | 5 a week | `FullText`, `OgImage` | Engines, assets on sale, tools |
|  | Game Developer | https://www.gamedeveloper.com/rss.xml | 2 a day | `FullText` | The industry: layoffs, sales, post-mortems |
|  | 80 Level | https://80.lv/feed | 20 a day | `FullText` | 3D art and technology of games, many posts |
|  | Steamworks | https://store.steampowered.com/feeds/news/group/4145017/ | 1 a week | — | Valve's announcements for developers |
|  | NVIDIA Developer | https://developer.nvidia.com/blog/feed | 9 a week | `FullText` | Graphics, AI, simulation |
|  | GPUOpen | https://gpuopen.com/feed.xml | 2 a week | `FullText` | AMD's libraries: FSR, tools |
|  | DirectX | https://devblogs.microsoft.com/directx/feed/ | 1 a week | `OgImage` | Agility SDK, new features |
|  | Khronos | https://www.khronos.org/feeds/news_feed | 1 a week | — | Vulkan, OpenXR, glTF |
|  | Dolphin | https://dolphin-emu.org/blog/feeds/ | rarely | — | The emulator's reports: small masterpieces |
|  | PCSX2 | https://pcsx2.net/blog/rss.xml | rarely | — | The PlayStation 2 emulator |

## The web

| | Source | Feed | Posts | Channel | About |
|---|---|---|---|---|---|
|  | web.dev | https://web.dev/static/blog/feed.xml | 2 a month | `FullText`, `OgImage` | New features of browsers |
|  | Chrome for Developers | https://developer.chrome.com/static/blog/feed.xml | 2 a week | `FullText`, `OgImage` | What is new in Chrome |
|  | WebKit | https://webkit.org/feed/ | 1 a week | `OgImage` | What is new in Safari |

## Notes

- **Daniel Lemire** refuses a browser's name (HTTP 520) and answers XFeeder's own (`Settings.HonestUserAgent`, on by default in Beta).
- **RustSec** wrote 30 advisories in the week of the check. Only your crates: `"Filters": { "Include": ["tokio", "/\\bserde\\b/"], "Fields": ["title"] }`.
- **Dan Luu, Phil Eaton, corrode, Baby Steps, This Week in GNOME** send their whole history every time (3 to 8 MB). XFeeder asks first whether it changed, so it matters only when it did, or on a metered link.
- **GitHub Blog**: the feeds of its sections (`/engineering/feed/`) lead to the whole blog since it moved to blog.github.com (December 2026). One section: `"Filters": { "Include": ["engineering"], "Fields": ["categories"] }`.
- Releases of a project on GitHub: `https://github.com/<owner>/<repository>/releases.atom`.

## Ready to paste: the ⭐ ones

The webhook addresses go into `.env`; leave out a channel you do not want.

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

How many posts that is: Rust: about 5 a day, Engineering: about 6 a day, Artificial intelligence: about 12 a week, Making games and graphics: about 3 a week.

## Checked and left out

| Site | Why (2026-12-23) |
|---|---|
| Netflix TechBlog, RPCS3 | 403 from a cloud machine, under either name; may work from yours |
| rachelbythebay, Brendan Gregg, Aras Pranckevičius | no answer to this cloud machine; may work from yours |
| Chris's Wiki | gives cloud networks one old entry on purpose |
| Bartosz Ciechanowski | the best interactive explanations there are; the last one is from December 2024: https://ciechanow.ski/atom.xml |
| fasterthanli.me, without.boats, Raph Levien, Mara Bos, Cliffle, Faultlore, Luca Palmieri, This Week in Bevy, Random ASCII, Lil'Log | worth reading back, no new posts for 6 months to 3 years |
| MDN blog, Mozilla Hacks | no new posts for 4 to 6 months |
| dystroy (`https://dystroy.org/blog/atom.xml`), Alice Ryhl (`https://ryhl.io/rss.xml`), Jack Wrenn (`https://jack.wrenn.fyi/atom.xml`) | the feeds work, but have written nothing for 5, 13 and 9 months |
