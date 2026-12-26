# Alerts: a word in any of your feeds

[← Index](README.md) · [Polski](alerts.pl.md)

Some things have no feed of their own: a game that everybody writes about, a hole in a program you use, the
servers of an MMO that close, the free games of Amazon Prime. The feeds you follow already write of them.
Since Beta 278a5ca (26 December 2026) one channel can look over the shoulders of all the others:

```json
"Alerts": {
  "Webhook": "${DISCORD_WEBHOOK}",
  "RSS": ["xfeeder://channels"],
  "Filters": { "Include": ["steam deck", "/\\bgta ?(6|vi)\\b/"], "ShowMatch": true }
}
```

`xfeeder://channels` stands for the feeds of all your other channels, `xfeeder://channel/Deals` for those of
the channel `Deals`. No site is asked again for it: this channel takes what the others have read, within seconds
of something new. Its first check posts nothing. With `ShowMatch` a post begins with the words around the one
that was found, when its title does not have it: "🔎 Works with laptops, **Steam Deck**, ROG Ally".

## Tried on what the sites really wrote

Counted with the filter of XFeeder on **26 December 2026**, over the 19,451 entries that the live run had saved
of about 1,000 feeds: as many as each feed lists, a day of a busy site and years of a quiet one. "Last week" is
what such a channel would have posted from 19 to 26 December.

| What | `Filters` | Found | Last week |
|---|---|---|---|
| A game that everybody writes about | `{ "Include": ["/\\bgta ?(6\|vi)\\b/", "/grand theft auto (6\|vi)\\b/"] }` | 132 entries of 48 feeds | 58 |
| A device | `{ "Include": ["steam deck", "steamos"] }` | 170 of 29 | 105, most of them ads (OLX): name only the channels of news |
| Holes in what you run | `{ "Include": [{ "title": "/steam\|discord\|linux\|debian\|ubuntu\|arch\|kde\|openssh\|sudo\|firefox\|chrome/", "contentSnippet": "/cve-\|vulnerab\|podatno\|exploit\|backdoor/" }] }` | 20 of 14 | 9: five sites on the backdoor in Debian's anacron, the first on 25 December at 05:46 UTC |
| Games whose servers close | `{ "Include": [{ "title": "/shut(ting\|s)? down\|shutdown\|end of service\|wyłącz\\w* serwer/", "contentSnippet": "/\\bgames?\\b\|mmo\|studio/" }] }` | 4 of 4 | 2: Aion in North America, Destiny's mobile game |
| Rust the language, not the game | `{ "Include": [{ "title": "/\\brust\\b/" }], "Exclude": ["facepunch", "/\\bwipe\\b/"] }` | 192 of 42 | 25 |
| Playing on Linux | `{ "Include": [{ "title": "/\\b(proton\|dxvk\|vkd3d\|gamescope\|mangohud\|lutris\|heroic)\\b/" }], "Exclude": ["proton services", "protonmail", "proton vpn"] }` | 13 of 9 | 3 |
| Words that are rare enough by themselves | `{ "Include": ["cachyos", "hyprland"] }` | 70 of 10 | 4 |
| Free games of Amazon Prime (Luna), which has no feed | `{ "Include": ["prime gaming", "amazon luna"] }` | – | one on 25 December (ppe.pl); the list of a month comes in its first days |

## What it takes to be right

- **A name of its own** ("cachyos") needs nothing else. A common word needs a second field: an object fits when
  all of its fields do, so "linux" in the title and "backdoor" in the text find news, and either alone finds
  hundreds.
- **Look in the title** when a text can have the word by the way. Of 20 finds of the names of
  graphics cards ten were videos whose description ends with links to shops.
- **Prices**: with `"MaxPrice"` name the channel of the deals, not all. `"RSS": ["xfeeder://channel/Deals"],
  "Filters": { "Include": ["/rx ?9060 ?xt/"], "MaxPrice": 1500 }` posts the card when a deal names it for up to 1500.
- **One feed too loud**: `"Feeds": { "olx.pl": { "Include": ["oled"] } }` inside `Filters` is a further filter
  for that feed alone.
- **Try it first**: `xfeeder preview --channel Alerts --saved` says how many of the entries that XFeeder has saved
  pass, of how many feeds and of the last week, and lists the newest with the words that were found. It asks
  nobody. This is how the table above was made.
- A mention with a sound: `"Ping": "ID of a role"` in the channel.
