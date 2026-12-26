# HTTP and TLS

**English** · [Polski](http-and-tls.pl.md) · [All notes](README.md)

Asking hundreds of servers the same question all day, quickly and politely.

## Timeouts

- One timeout for the whole request is either too short for a large feed or too long for a dead
  server. XFeeder has one for the headers, one for silence while the body arrives, and a deadline
  over all retries.
- A pooled connection can be closed by the server at the very moment it is picked. hyper 1.13
  fixed a request that then waited for ever
  ([hyper#4202](https://github.com/hyperium/hyper/issues/4202)); a timeout for silence is what
  ends such things until they are found.
- `Retry-After` belongs to the schedule, not to a sleep inside the request.

## Connections and sessions

- A TLS handshake costs more CPU than reading a small answer. rustls remembers the sessions of 32
  servers unless told otherwise; with feeds on 56 servers asked in turns, 110 of 112 connections
  began with a full handshake. With room for 256 there were none. 43 of 54 real servers resume.
- The client certificate question that comes up in the forum
  ([topic](https://users.rust-lang.org/t/142512)) has a short answer for a client like this one:
  it needs no certificate of its own, only the roots to check the server's.

## Asking less

- `ETag` and `Last-Modified` are the cheapest check there is, where they work. Many servers date
  the feed anew at every request, so a 200 is not news: see [Feeds in 2026](feeds-2026.md).
- Ask in proportion to how often something appears, and slower after errors. A feed that is down
  for hours should be noticed soon after it is back: at most a quarter of the outage later.
- One answer for all who need it. How old it may be is for each of them to say, not for the cache: two
  minutes for a channel that posts at once, half its interval for one that makes a daily list. And who
  finds something new tells the others. Twelve feeds in three channels: 61 requests instead of 183,
  the posts as early as before.
- Several who ask at the same moment are another case: the first one asks and the others wait for it
  ([request coalescing](https://fasterthanli.me/articles/request-coalescing-in-async-rust)). The part
  to get right is the first one being cancelled: the others must not wait for ever. `tokio`'s
  `OnceCell` lets the next one begin then.
- A user agent that says who is asking and where to complain. Feeds are fetched as any reader
  does; a page that wants to be sure of a human is left alone.

## Under which name

- A browser's User-Agent opens fewer doors than one's own. 290 sites with feeds, asked on
  23 December 2026:

| Name | Sites that answered with a feed |
| --- | --- |
| `Chrome/120` (what XFeeder says) | 242 |
| `XFeeder/3.1 (+https://github.com/…)` | 252 |
| the first, and the second after a refusal | 253 |

- The eleven that refuse the browser's name see that it is not one (every blog on WordPress.com
  does) or find a Chrome of 2023 too old
  ([why](https://utcc.utoronto.ca/~cks/cspace-bad/cspace-old-browser.html)). Wikimedia asks for an
  honest name in its [policy](https://foundation.wikimedia.org/wiki/Policy:User-Agent_policy).
- Going from a browser's name to one's own after a refusal says more about who asks, so it hides
  nothing; the other way round it would. A limit (429) is kept under any name.
- What a refusal looks like: 403, 406, 520 when the server hangs up behind Cloudflare, and 202 with
  a page where a firewall wants to look at the visitor first.

## Limits that belong in every client

- A maximum size *after* decompression, checked while reading; `Content-Length` is only a hint for
  the first allocation.
- Addresses found in feeds lead to public hosts only, also after a redirect and after the name was
  resolved: check the address that is connected to, not the name.
- Tokens are in URLs (webhooks, Telegram): every log line goes through one function that removes
  them.
