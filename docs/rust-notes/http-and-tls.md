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
- A user agent that says who is asking and where to complain. Feeds are fetched as any reader
  does; a page that wants to be sure of a human is left alone.

## Limits that belong in every client

- A maximum size *after* decompression, checked while reading; `Content-Length` is only a hint for
  the first allocation.
- Addresses found in feeds lead to public hosts only, also after a redirect and after the name was
  resolved: check the address that is connected to, not the name.
- Tokens are in URLs (webhooks, Telegram): every log line goes through one function that removes
  them.
