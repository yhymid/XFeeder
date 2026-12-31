# XFeeder 3.1 — Architecture, Reliability, Security and Ecosystem Research

> Research snapshot: 2026-12-31. Target: `main` at `ae46130da5227c3c37ed273ee50e890937556b4e`, package version 3.1.0. This document distinguishes code verified in the repository from recommendations and items that still require runtime validation. It is not a claim that every dependency or every line of the codebase has been audited.

## 1. Executive summary

XFeeder 3.1 is a Rust feed polling and delivery service with an optional Python/Chromium scraping fallback and a server-rendered dashboard. The core design is coherent: a scheduler drives a feed pipeline; shared HTTP policy governs network access; parsers normalize heterogeneous sources; delivery adapters target Discord and Telegram; durable JSON stores track feed health and delivery identity; diagnostics and telemetry expose runtime behavior.

The strongest engineering choices are:
- conditional HTTP fetching and saved snapshots;
- per-destination delivery history and persist-after-send behavior;
- no generic automatic retries for non-idempotent POST operations;
- bounded HTTP/browser concurrency and response-size limits;
- a DNS-aware public-only policy for untrusted feed-derived URLs;
- an optional browser fallback instead of making Chromium mandatory;
- atomic state replacement and fail-closed behavior when durable state is unsafe;
- a dashboard separated from the worker process and without a JavaScript runtime.

The most actionable finding in this pass is a Discord rate-limit retry issue: `discord_retry_ms` clamps server-provided retry durations to a maximum of 15 seconds. A Discord 429 response can require a longer wait. Retrying before the server's stated `retry_after` / reset time risks repeated 429s and unnecessary invalid requests. This should be fixed before treating rate-limit handling as complete.

A second high-priority hardening task is to make the `public-only` IP classification demonstrably complete against IANA's current special-purpose registries, particularly IPv6. The custom resolver is a strong foundation, but a hand-maintained range heuristic should be covered by table-driven registry-derived tests.

## 2. Repository and build status

- Repository: [yhymid/XFeeder](https://github.com/yhymid/XFeeder)
- Branch: `main`
- Audited HEAD: `ae46130da5227c3c37ed273ee50e890937556b4e`
- Package: `xfeeder 3.1.0`
- Rust edition: 2024
- Declared MSRV: Rust 1.88
- CI for the audited HEAD: success
- Docker images workflow for the audited HEAD: success

The CI workflow runs formatting, Clippy with warnings denied, Clippy with `live-pics`, tests, release build, config-fixture validation, and an MSRV check derived from `Cargo.toml`. A successful workflow proves those commands passed on the CI runner; it does not prove browser behavior on every host, production deliverability, or complete protocol compatibility.

## 3. Architecture map

```text
config.json + .env
       |
       v
 config / normalization
       |
       v
 app scheduler ---- config reload / cancellation / graceful stop
       |
       +---- feed pipeline
       |       |
       |       +---- shared HTTP client (reqwest)
       |       +---- challenge detection
       |       +---- Scrapling browser fallback
       |       +---- optional FlareSolverr-compatible solver
       |       +---- parser chain -> normalized entry model
       |
       +---- filtering / identity / first-run baseline
       |
       +---- per-destination delivery buckets
       |       +---- Discord webhook (Components V2)
       |       +---- Telegram Bot API
       |
       +---- state stores
       |       +---- cache.json (delivery identities)
       |       +---- cache.feeds.json (validators, snapshots, feed health)
       |       +---- sent.json (Discord message IDs and source entries)
       |       +---- clearance.json (optional browser clearance reuse)
       |
       +---- telemetry / diagnostics
                     |
                     v
          dashboard process (Axum, server-rendered HTML)
                     |
             config/.env edits
             request files to worker
             telemetry/activity snapshots
```

### Module responsibilities verified in source

| Module | Responsibility |
|---|---|
| `main.rs` | CLI, Tokio runtime, signal handling, worker/dashboard entry points. |
| `config.rs` | dotenv parsing, environment substitution, legacy/schema-v2 config, channel normalization, validation, network policy. |
| `app.rs` | Scheduler, channel execution, per-target buckets, pacing, reload, cancellation and graceful shutdown. |
| `feed.rs` | Conditional fetch, challenge analysis, saved-snapshot replay, Scrapling fallback, parser chain, circuit breaker. |
| `http.rs` | Shared reqwest clients, GET retry policy, timeouts, response cap, concurrency, bandwidth shaping, DNS and redirect policy. |
| `parsers.rs` / `xmltree.rs` | YouTube, Atom, XML/RSS, JSON, API and HTML fallback parsing. |
| `scrapling.rs` | Persistent Python worker protocol and browser mode selection. |
| `solver.rs` | FlareSolverr-compatible `/v1` integration. |
| `deliver.rs` | Discord Components V2, Telegram HTML delivery and Discord-channel source reader. |
| `state.rs` | Durable JSON state, atomic writes, corrupt-file quarantine and unsafe-state latch. |
| `sent.rs` | Bounded Discord sent-message history for rerender and post merging. |
| `diagnostics.rs` / `telemetry.rs` | Bounded event recording, latency summaries, counters and runtime snapshots. |
| `dashboard.rs` / `dashboard/ui.rs` | Authenticated API, server-rendered HTML forms, settings, activity, logs and worker requests. |

## 4. Feed ingestion and parsing

### What is already present

- RSS 2.0, Atom and JSON Feed parsing.
- Specialized parsers for YouTube, GitHub API, Steam events, Mojang and other source shapes.
- HTML fallback and feed autodiscovery from page metadata.
- Conditional requests and persisted validators.
- Charset detection from BOM, HTTP `Content-Type`, XML declaration and HTML meta declaration.
- Relative link resolution against the entry/feed URL.
- Challenge-page detection that does not treat HTTP 200 as proof of success.
- Saved snapshot replay when a fetch fails, with a per-feed circuit breaker.
- First-run baseline behavior so a newly added feed does not replay its entire backlog by default.
- Per-channel include/exclude filters, regex, field selection and maximum-age filtering.
- Feed profiles and preview commands for inspection and testing.

### Standards implications

- Atom is specified by [RFC 4287](https://www.rfc-editor.org/rfc/rfc4287/). Atom entry `id` is an identifier, not necessarily a URL; `updated` and `published` have distinct meanings.
- RSS 2.0's `guid` is an opaque string unless `isPermaLink` is true; do not normalize every GUID as a URL. See the [RSS Advisory Board specification](https://www.rssboard.org/rss-specification).
- JSON Feed 1.1 uses `application/feed+json`, with `application/json` as a compatibility fallback. It supports `id`, `url`, `external_url`, `content_text`, `content_html`, attachments, authors and extensions. The specification recommends Conditional GET and practical response sizes. See [JSON Feed 1.1](https://www.jsonfeed.org/version/1.1/).
- HTTP conditional requests should respect validators and 304 responses as defined by HTTP semantics; do not update a snapshot or validator from an unresolved challenge page. See [RFC 9110](https://datatracker.ietf.org/doc/html/rfc9110/).
- YouTube's channel Atom feed URL commonly uses `/feeds/videos.xml?channel_id=...`; handle it as an ordinary Atom source where possible, not as a guarantee of a stable undocumented API.

### Recommended parser work

1. Build a single conformance matrix for RSS/Atom/JSON Feed fields and malformed input.
2. Add explicit fixtures for opaque RSS GUIDs, duplicate Atom IDs, entries whose `updated` changes after publication, timezone offsets, missing dates, and invalid-but-parseable date strings.
3. Add feed-level and entry-level identity collision tests. Identity must remain stable when title or content changes, and must not merge unrelated entries that reuse a GUID across feeds.
4. Verify namespace handling, XML entities, nested XHTML content, CDATA, malformed encodings and large XML depth.
5. Keep parser work bounded by response-size and complexity limits; HTML fallback must not become an unbounded page scraper.

## 5. Scheduling, state and delivery reliability

### Current strengths

- The scheduler has per-channel intervals, a 30-second scheduling tick, failure backoff, optional bounded channel concurrency and graceful shutdown.
- The worker maintains distinct delivery buckets per channel, feed and destination.
- A successful send is persisted before the inter-message delay, reducing the duplicate window during shutdown.
- Discord sends request a server-confirmed response (`wait=true`) so the returned message ID can be stored.
- Generic POST requests are not retried automatically because the server may have accepted the request even when the client did not receive the response.
- Discord has a dedicated 429 retry path; deleted/unavailable destinations are marked unreachable instead of retrying every pending item.
- State writes use a temp file, restrictive permissions, fsync, atomic rename and directory sync where supported.
- Corrupt state is preserved in quarantine and the worker refuses to silently start with an empty delivery history.

### Important delivery semantics

“Never posts twice” is a practical deduplication goal, not a mathematical exactly-once guarantee across a remote HTTP API and a local JSON file. If a remote service accepts a message but the connection fails before XFeeder receives the confirmation, the sender cannot always know whether delivery happened. Blindly retrying can duplicate; never retrying can lose a message if the server did not accept it.

Keep the current no-blind-POST-retry rule. Improve observability around ambiguous delivery outcomes and provide an explicit reconciliation path (for example, inspect the Discord channel/message history where possible) rather than claiming impossible exactly-once semantics.

### P1 finding — Discord 429 wait is capped too low

In `src/deliver.rs`, `discord_retry_ms` reads the JSON `retry_after`, `x-ratelimit-reset-after`, or `retry-after`, but clamps the selected wait to 500–15,000 ms. Discord documents `retry_after` as the number of seconds to wait and recommends using response headers/body rather than hard-coded limits. A server-directed delay longer than 15 seconds is therefore shortened.

**Recommended fix:**
- Parse body `retry_after` as seconds, header `Retry-After` as delta-seconds or HTTP-date, and `X-RateLimit-Reset-After` as seconds.
- Do not retry before the server's required time. Add only positive jitter after the minimum, never subtract from it.
- If the required wait exceeds the current channel/request budget, persist a scheduled retry/defer state and release the scheduler rather than holding a worker slot indefinitely.
- Distinguish `global`, `user`, and `shared` rate-limit scopes; shared/resource limits should not be treated as an app-global pause.
- Add deterministic tests for 0.5 s, 15 s, 30 s, 60 s, HTTP-date headers, missing headers, global scope, cancellation during wait and repeated 429s.

Reference: [Discord rate limits](https://docs.discord.com/developers/topics/rate-limits).

### Telegram delivery

The code currently caps text at 4096 characters and photo captions at 1024, which aligns with the Bot API's documented constraints. The Bot API also has file-size and dimension limits for `sendPhoto`; validate remote image size/dimensions and error handling before expanding media support. Parse Telegram's structured `ResponseParameters.retry_after` on 429 and test it separately from Discord's rate-limit model.

Reference: [Telegram Bot API](https://core.telegram.org/bots/api).

## 6. HTTP, bandwidth and SSRF security

### Current implementation

- Reuses shared reqwest clients.
- Explicitly disables system proxy use unless the configured proxy is enabled; public-only requests disable proxies.
- Uses setup/idle/request deadlines, cancellation, bounded concurrency and a configurable response-body cap (default 16 MiB in the configuration documentation).
- Streams response bodies and checks the cap after decompression.
- Applies optional bandwidth shaping and reports approximate network rates.
- Retries transient GET failures with bounded attempts, exponential backoff and jitter; long `Retry-After` values are deferred to a later feed check.
- Does not automatically retry POST/PATCH.
- Has a public-only URL policy and custom DNS resolver. The resolver rejects empty, mixed or non-public DNS answers. Redirects are capped at 10 and checked again.
- Feed-discovered URLs and image checks are forced through public-only HTTP even if the global policy is unrestricted; Scrapling is disabled for those untrusted derived URLs.

### P1 hardening task — IP classification must follow IANA registries

The current `is_public_ip` implementation is a hand-maintained IPv4/IPv6 range check. The IPv6 branch first limits destinations to global-unicast `2000::/3`, then excludes selected prefixes. This is safer than accepting arbitrary IPv6, but the explicit exceptions should be checked against the complete, current IANA special-purpose registry rather than assumed complete.

**Recommended fix:**
- Generate or maintain table-driven IPv4 and IPv6 prefix tests from the [IANA IPv4 Special-Purpose Registry](https://www.iana.org/assignments/iana-ipv4-special-registry) and [IANA IPv6 Special-Purpose Registry](https://www.iana.org/assignments/iana-ipv6-special-registry).
- Review every prefix where `Globally Reachable` is false; do not assume all addresses inside global-unicast allocation space are public destinations.
- Explicitly test loopback, private, link-local, shared address space, multicast, documentation, benchmarking, discard-only, IPv4-mapped IPv6, NAT64, Teredo/transition, 6to4 and IPv6 special-purpose ranges.
- Keep the current DNS connection-time validation and redirect checks. OWASP stresses that checking DNS separately is insufficient unless the HTTP client connects only to the validated addresses.
- Ensure retries, redirects, image checks, feed autodiscovery, solver and browser fallback cannot escape the selected outbound policy.

References: [OWASP SSRF Prevention](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html), [reqwest custom DNS resolver](https://docs.rs/reqwest/latest/reqwest/dns/trait.Resolve.html), [IANA IPv4 registry](https://www.iana.org/assignments/iana-ipv4-special-registry), [IANA IPv6 registry](https://www.iana.org/assignments/iana-ipv6-special-registry).

### Other network tests

- DNS answers that mix public and private addresses must fail closed.
- Redirect chains must revalidate every hop, including HTTPS→HTTP, nonstandard ports and redirect loops.
- DNS rebinding must not cause a second unvalidated lookup at connect time.
- Verify URL normalization, trailing dots, IPv6 literals, userinfo, IDNs, unusual ports and malformed authorities.
- Validate that configured proxies cannot bypass public-only mode.
- Ensure all image HEAD/range checks use the same public-only path.
- Exercise slow headers, slow body, compressed expansion, chunked bodies, premature EOF, cancellation and oversized bodies.

## 7. Scrapling, Cloudflare and browser fallback

### Current implementation

- Python is optional; the core RSS/Atom/JSON path remains Rust.
- The Rust binary embeds `browser_worker.py` and starts one persistent Python process when needed.
- The worker speaks line-delimited JSON and keeps browser sessions warm.
- Plain HTTP is attempted first. Scrapling modes are selected from anti-bot signals and configuration.
- A 200 response is not accepted automatically; returned content is inspected to reject challenge/interstitial pages.
- Browser concurrency is controlled separately from ordinary HTTP concurrency.
- Resource-saving settings and a FlareSolverr-compatible solver are available.
- Scrapling 0.5 migration work is documented; old DynamicSession APIs were removed upstream and replaced by StealthySession/RemoteSession paths.

### Important Cloudflare caveat

Cloudflare documents `cf_clearance` as proof that a visitor passed a challenge and says it is tied to the specific visitor/device. XFeeder's optional clearance reuse stores cookies and the browser User-Agent (0600 file) and replays them through plain HTTP. This can be a useful optimization for a stable host/runtime, but it is not a universal browser-to-HTTP equivalence guarantee: TLS/client fingerprint, IP, cookie scope, expiry and challenge policy can still cause rejection.

Keep reuse opt-in and temporary. Treat a rejected cookie as stale, discard it, and fall back to the browser. Do not log cookie values or expose them through the dashboard. Measure the saved-cookie path and browser fallback separately.

### Recommended browser hardening

1. Pin and test a supported Scrapling version range; test 0.4.15 and 0.5.x only if both remain intentionally supported.
2. Add worker startup, timeout, malformed JSON, child crash, stderr flood, process-group cleanup and browser orphan tests.
3. Ensure one request timing out cannot desynchronize the line-delimited request/response stream.
4. Make page/resource limits explicit: navigation timeout, total response bytes, DOM size, download size, page count, image/media/font resources and browser memory.
5. Keep browser concurrency low and explicit. A single shared browser page/session is stateful; requests must not race through it unless the worker implements per-request page isolation.
6. Treat browser mode as a costly, optional escape hatch. Do not let a feed silently force browser mode for every poll unless the operator explicitly opts in.
7. Test challenge false positives: ordinary Cloudflare-proxied RSS, pages mentioning “captcha”, empty feeds, soft 404s, fake 200s and real challenge pages.

References: [Scrapling fetcher selection](https://github.com/D4Vinci/Scrapling/blob/main/docs/fetching/choosing.md), [Scrapling v0.5 migration](https://github.com/D4Vinci/Scrapling/blob/main/docs/migrating-to-v0.5.md), [Cloudflare clearance](https://developers.cloudflare.com/cloudflare-challenges/concepts/clearance/).

## 8. Dashboard and operational security

### Current strengths

- Dashboard and worker run as separate processes.
- The dashboard does not directly send feed posts or overwrite worker-owned history files.
- Worker actions are passed through request files.
- Password required for non-loopback exposure.
- Host and Origin checks, session cookie, login rate limiting and configurable session lifetime.
- HttpOnly and SameSite=Strict cookie; Secure over HTTPS.
- Strict CSP with `default-src 'none'`; no JavaScript.
- Secret values are masked; logs/activity/diagnostics redact webhook URLs and bot tokens.
- Config saves use revision checks to avoid silently overwriting concurrent edits.
- Request bodies are bounded; the dashboard documentation describes a 2 MiB limit.

### Operational checks still needed

- Verify reverse-proxy deployment with trusted public origin and forwarded headers; never trust arbitrary client-supplied forwarding headers.
- Verify permissions/ownership for config, .env, cache, sent, clearance, telemetry and request directories.
- Test symlink/path traversal behavior for config and environment-file paths.
- Confirm dashboard actions cannot write arbitrary files or invoke arbitrary commands.
- Test multiple dashboard instances and worker restarts against request-file replay.
- Test session expiry, restart invalidation, password changes and brute-force limiter behavior.
- Ensure logs never contain raw URL query tokens, Telegram bot tokens, webhook URLs, clearance cookies or authorization headers.

## 9. Performance and benchmark methodology

The README reports approximately 35 MB memory and 1.5% CPU with 10 channels and 32 feeds. Treat this as a useful observed workload, not a portable benchmark result: the hardware, browser state, polling intervals, feed payloads and measurement method must accompany any comparison.

Measure separately:
- scheduler lateness and time waiting for the next poll;
- DNS/connect/TLS, time to first byte, body download and parse time;
- Scrapling startup, browser navigation and DOM extraction;
- filtering, deduplication and state persistence;
- queue wait, Discord/Telegram request time and rate-limit delay;
- RSS/PSS for Rust worker, Python worker and Chromium;
- CPU at idle, under plain HTTP, under browser fallback and during delivery bursts;
- memory growth across 24-hour and multi-day runs.

Use p50/p90/p95/p99, not only averages. Record feed count, channel count, poll intervals, body sizes, browser concurrency, HTTP concurrency, bandwidth profile, OS/kernel, Rust version, Python/Scrapling version and storage medium.

Recommended benchmark profiles:
1. 10 channels / 32 feeds (the documented baseline).
2. 100 channels / 500 feeds with conditional 304 responses.
3. 500 feeds with a small fraction blocked by Cloudflare.
4. burst of 100 new entries across multiple destinations.
5. slow network with a strict bandwidth profile.
6. a 24-hour soak with changing config and worker restarts.
7. malformed and oversized feeds to verify bounded resource use.

## 10. Dependency and deployment policy

- Keep `Cargo.lock` committed and use `--locked` in CI/release.
- Record the actual transitive dependency graph for security and license audits; direct dependency versions alone are not sufficient.
- Run `cargo audit` and `cargo deny` (or an equivalent policy) on a schedule and before releases.
- Keep Scrapling's Python requirements pinned and reproducible; do not assume Python dependencies are covered by Cargo's audit.
- Keep the slim Rust-only Docker image independent of Chromium; browser and SteamCMD features should remain explicit image/build variants.
- Test UID/GID, read-only filesystem, writable data volume, restart policy, graceful stop, DNS, proxy and outbound policy in Docker.
- Verify release archives contain only the intended runtime files and never include `.env`, tokens, cache, clearance cookies, diagnostics or browser profiles.

## 11. Prioritized roadmap

### P0 — reliability/security before feature expansion
- [ ] Fix Discord 429 handling so it never retries before the server-provided delay.
- [ ] Build IANA-derived IPv4/IPv6 public-address test vectors and close classification gaps.
- [ ] Add end-to-end tests for delivery ambiguity, persistence failure, restart after send, and destination deletion.
- [ ] Verify Telegram 429 `retry_after` handling and add structured delayed retry.
- [ ] Audit every untrusted URL path: autodiscovery, entry images, image fallbacks, article links, solver and redirects.
- [ ] Test Scrapling worker crash/timeout/cleanup and browser memory limits.

### P1 — observability and operational robustness
- [ ] Add a delivery state machine: queued → sending → confirmed / rejected / ambiguous → deferred / reconciled.
- [ ] Persist retry scheduling across restarts without holding a channel worker during long Retry-After delays.
- [ ] Add a metrics view for 429 scope, retry-after, retry count, and delivery ambiguity.
- [ ] Add health checks for stale worker telemetry, stuck browser worker and stale request files.
- [ ] Add a state backup/restore command and document a recovery drill.
- [ ] Publish reproducible load-test scripts and machine-readable benchmark output.

### P2 — product improvements (only after P0/P1)
- [ ] OPML import/export and bulk feed management.
- [ ] Digest/quiet-hours mode and per-destination templates.
- [ ] More source adapters only where a stable public API or feed exists.
- [ ] Improve Telegram media groups and long-post splitting without violating API limits.
- [ ] Optional full-text article extraction with per-host limits and public-only URL enforcement.
- [ ] Better dashboard feed health and retry controls.

### Explicit non-goals unless product direction changes
- Do not add a mandatory browser runtime to the default binary/container.
- Do not add a general-purpose arbitrary URL fetch proxy.
- Do not claim exactly-once delivery across remote APIs and local persistence.
- Do not enable automatic adaptive behavior that silently changes operator-set limits.
- Do not add a new database or message broker without measured evidence that JSON state is the bottleneck.

## 12. Sources

### Repository sources
- [README](https://github.com/yhymid/XFeeder/blob/main/README.md)
- [Cargo.toml](https://github.com/yhymid/XFeeder/blob/main/Cargo.toml)
- [Architecture](https://github.com/yhymid/XFeeder/blob/main/docs/architecture.md)
- [Roadmap](https://github.com/yhymid/XFeeder/blob/main/docs/roadmap.md)
- [Dashboard guide](https://github.com/yhymid/XFeeder/blob/main/docs/dashboard.md)
- [Security policy](https://github.com/yhymid/XFeeder/blob/main/SECURITY.md)
- [HTTP implementation](https://github.com/yhymid/XFeeder/blob/main/src/http.rs)
- [Delivery implementation](https://github.com/yhymid/XFeeder/blob/main/src/deliver.rs)
- [Feed pipeline](https://github.com/yhymid/XFeeder/blob/main/src/feed.rs)
- [Scrapling adapter](https://github.com/yhymid/XFeeder/blob/main/src/scrapling.rs)
- [State store](https://github.com/yhymid/XFeeder/blob/main/src/state.rs)
- [CI workflow](https://github.com/yhymid/XFeeder/blob/main/.github/workflows/ci.yml)

### External specifications and official documentation
- [RFC 4287 — Atom](https://www.rfc-editor.org/rfc/rfc4287/)
- [RSS 2.0 specification](https://www.rssboard.org/rss-specification)
- [JSON Feed 1.1](https://www.jsonfeed.org/version/1.1/)
- [RFC 9110 — HTTP Semantics](https://datatracker.ietf.org/doc/html/rfc9110/)
- [Discord rate limits](https://docs.discord.com/developers/topics/rate-limits)
- [Discord webhook resource](https://docs.discord.com/developers/resources/webhook)
- [Telegram Bot API](https://core.telegram.org/bots/api)
- [GitHub REST API rate limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api)
- [Scrapling fetcher selection](https://github.com/D4Vinci/Scrapling/blob/main/docs/fetching/choosing.md)
- [Scrapling v0.5 migration](https://github.com/D4Vinci/Scrapling/blob/main/docs/migrating-to-v0.5.md)
- [Cloudflare clearance](https://developers.cloudflare.com/cloudflare-challenges/concepts/clearance/)
- [OWASP SSRF Prevention](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html)
- [IANA IPv4 Special-Purpose Registry](https://www.iana.org/assignments/iana-ipv4-special-registry)
- [IANA IPv6 Special-Purpose Registry](https://www.iana.org/assignments/iana-ipv6-special-registry)
- [reqwest DNS resolver API](https://docs.rs/reqwest/latest/reqwest/dns/trait.Resolve.html)

## 13. Research limitations

- Repository files and selected implementation paths were inspected; this is not a full formal security audit or exhaustive source-code review.
- CI status is taken from the GitHub Actions run for the audited HEAD; no claim is made about production deployment state.
- Cloudflare behavior depends on each site's challenge configuration and may change independently of XFeeder.
- The benchmark numbers in README/CHANGELOG are project observations and should not be generalized without their full environment and workload.
- External API limits are subject to change; code must follow response metadata rather than hard-coded assumptions.
