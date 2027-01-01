# XFeeder Beta — Full Static Source Audit

**Snapshot:** 2026-12-31  
**Branch:** `Beta`  
**Audited source snapshot:** `caaa413905b7e83251f4e4b5d9305e90a77b1355` (2026-12-31 10:12 UTC; subsequent commits in this audit changed documentation only)  
**Package:** 3.1.0 · Rust 2024 edition · declared MSRV 1.88

> **What became of it:** every finding was looked up and, where that was possible, tried afterwards. Most
> were fixed in 3.2 or right after it; some hold on paper only, and a few are wrong. The
> [roadmap](roadmap.md#beta-source-audit-2026-12-31) says which, finding by finding.

> This audit uses Beta as the source of truth, not main. No source code was changed. No CLI, build, test, Clippy, Docker build, benchmark or CI workflow was executed. Findings are static-review results; runtime impact is marked where it has not been reproduced.

## 1. Scope and repository inventory

The recursive Git tree contains 375 tracked files (6,793,914 bytes): 137 Rust files, one Python file, 96 Markdown files, 51 JSON files, 54 files under `docs/`, 144 test/fixture-related paths and four GitHub workflow files. The `src/` tree accounts for 4,587,581 bytes.

All Rust modules were inventoried and scanned for public structure, tests and risk-sensitive operations (filesystem, process execution, network, concurrency, panic/unwrap paths and unsafe code). Critical paths were read in depth: startup/configuration, scheduler/feed pipeline, HTTP and redirect policy, delivery/retry handling, state persistence and in-flight journal, Scrapling process protocol, SteamCMD/Steam network integration, and dashboard request/write paths. English docs, relevant Polish mirrors, workflows, Docker/deployment assets and dependency manifests were inspected.

The 144 test/fixture-related paths are not 144 tests. This was not a semantic line-by-line review of every binary screenshot, generated fixture or every byte of fixture data. No runtime tests were run, so this report does not claim that Beta builds or that its tests pass.

## 2. Executive summary

Beta has a substantial Rust architecture. Strong areas include separation of ingestion and delivery, per-destination history, a write-ahead send journal, conditional HTTP, bounded normal HTTP bodies, a dedicated Scrapling process, explicit shutdown/health signalling and a no-JavaScript dashboard.

The most important findings:

1. **The send journal fails open on read/parse errors.** A damaged or unreadable `cache.sending.json` is treated as empty and can then be cleared. This can erase the only record of an ambiguous send.
2. **The public-only IPv6 classifier accepts special-purpose non-public prefixes.** At least `3fff::/20` and `2001:2::/48` pass the current predicate although IANA marks them not globally reachable.
3. **The proxy-backed public-only path has a DNS time-of-check/time-of-use gap.** XFeeder validates DNS locally, then a proxy resolves the hostname independently.
4. **Discord 429 handling can retry before the server's deadline.** Long shared-resource delays are not consistently preserved; the body-only fallback caps `retry_after` at 15 seconds.
5. **Scrapling output has no explicit byte cap.** A full browser response is emitted as one JSON line and read into an unbounded Rust string, bypassing the normal HTTP body cap.
6. **Dashboard writes have correctness gaps.** Webhook name allocation ignores process-environment overrides; config save/Undo are not one serialized transaction; failed webhook verification is treated as success.
7. **Feed normalization and scheduler grouping have edge cases.** A suffix-only YouTube host test can match unrelated domains, raw JSON regexes can alter text values, and all `*.co.uk` domains share one scheduler site key.
8. **Steam PICS has two persistence failure paths.** An unreadable or malformed state file is silently treated as a fresh baseline, and a failed state save clears its dirty flag before the write succeeds.
9. **Dashboard request processing has a head-of-line starvation condition.** A full batch of the oldest `Forget` requests can remain pending indefinitely and prevent newer dashboard actions from ever being examined.
10. **Steam PICS has additional long-term storage growth risks.** Historical AppID snapshots are never pruned, and the optional raw change log uses a pre-append rotation threshold rather than a hard output-size cap.

These do not make every deployment unsafe. Some findings depend on optional settings (notably `Proxy.Content`), and the sections below separate source-confirmed behavior from unverified runtime impact.

## 3. Severity and confidence

- **P1 — High:** can cause duplicate/lost delivery, defeat a security boundary or repeatedly violate a remote API retry instruction.
- **P2 — Medium:** can cause incorrect configuration, denial of service, resource exhaustion, significant performance loss or misleading operator feedback.
- **P3 — Low / hardening:** maintainability, reproducibility, dependency governance or documentation quality.
- **Confirmed in code:** the behavior is directly visible in the reviewed source.
- **Strong inference:** the race or impact follows from the implementation but was not reproduced in a running process.
- **Needs runtime verification:** depends on remote service behavior or deployment topology.

---

## 4. Findings

### P1 — Delivery journal treats corruption as “nothing in flight”

**ID:** `DELIVERY-001` · **Confidence:** confirmed in code.

Evidence: [`src/in_flight.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/in_flight.rs#L68-L74) maps every filesystem read error and JSON parse error to an empty vector. [`src/app.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/app.rs#L778-L830) consumes that vector during startup and then clears the journal.

A missing file is a normal empty journal. A permission error, truncated file or malformed JSON is not equivalent to a missing file.

Failure path:
1. A post is recorded in `cache.sending.json`.
2. The process ends after the remote endpoint may have accepted the post but before delivery history is durably updated.
3. The journal becomes unreadable or malformed.
4. `left()` returns an empty list instead of an error.
5. Startup clears the journal.
6. The feed can later be sent again because the ambiguous delivery record was lost.

This is inconsistent with the stricter corruption handling used by the main delivery-history store.

**Fix:** return a typed result from `left()`; treat only `NotFound` as empty; quarantine malformed/unreadable/oversized journals and block delivery pending resolution; cap file size; never clear after a failed read. Add tests for missing, empty, truncated, malformed, oversized, unreadable and partially written journals.

### P1 — Public-only IPv6 policy misses special-purpose ranges

**ID:** `SSRF-001` · **Confidence:** confirmed in code and IANA registry.

Evidence: [`src/http.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/http.rs) accepts IPv6 in `2000::/3`, excluding selected prefixes (`2002::/16`, `2001:0000::/32`, `2001:db8::/32`). The [IANA IPv6 Special-Purpose Registry](https://www.iana.org/assignments/iana-ipv6-special-registry) marks `2001:2::/48` (benchmarking) and `3fff::/20` (documentation) as not globally reachable. Both fit the broad accepted range and are not excluded. [RFC 9637](https://www.rfc-editor.org/rfc/rfc9637.html) says `3fff::/20` must not be used for actual traffic.

This matters because `outboundPolicy: "public-only"` is a security boundary for feed-derived URLs and images. A small hand-maintained exclusion expression will become stale as IANA registers new special-purpose ranges.

**Fix:** use a reviewed prefix table derived from IANA's IPv4/IPv6 registries and their `Globally Reachable` field, including more-specific exceptions. Add table-driven tests for every special-purpose prefix, including `2001:2::/48`, `3fff::/20`, documentation, link-local, unique-local, multicast, transition and mapped-address cases. Record the registry revision used.

### P1 — Proxy.Content validates DNS locally but the proxy resolves the hostname again

**ID:** `SSRF-002` · **Confidence:** strong inference; conditional on a proxy that resolves independently.

Evidence: [`src/http.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/http.rs) documents that the proxy looks the hostname up itself, so XFeeder looks it up locally first. The checked path validates the local DNS answer before the request and repeats checks for redirects.

Those are two independent DNS resolutions. If the answer changes between them, the proxy can connect to an address that XFeeder did not validate. A pre-check does not pin the address used by the proxy.

OWASP's [SSRF Prevention Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html) warns that a second unchecked DNS lookup can bypass validation and recommends ensuring the client connects only to validated addresses.

**Fix:** bypass proxies for untrusted feed-derived URLs, or require the proxy itself to enforce the same public-destination policy. If supported, send a pinned destination address while preserving the original hostname for Host, TLS SNI and certificate validation. Add a controlled DNS-rebinding test.

### P1 — Discord shared 429 handling can retry too early

**ID:** `DELIVERY-002` · **Confidence:** code path confirmed; live rate-limit impact not reproduced.

Evidence: [`src/deliver.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/deliver.rs#L1295-L1339): `channel_full()` only handles shared waits up to 60 seconds; `discord_wait()` prefers `X-RateLimit-Reset-After` and caps a body-only `retry_after` at 15 seconds. An existing test expects a body `retry_after: 2100` to become a 15-second wait. [Discord's official rate-limit documentation](https://docs.discord.com/developers/topics/rate-limits) defines JSON `retry_after` as a floating-point number of **seconds** and says to use the `Retry-After` header or the body field.

Problematic shared-resource path:
1. Discord returns `X-RateLimit-Scope: shared` and a long body `retry_after`.
2. `channel_full()` returns `None` because its wait budget is capped at 60 seconds.
3. `discord_wait()` can then prefer the webhook bucket's shorter `X-RateLimit-Reset-After`; if absent, it caps the body delay at 15 seconds.
4. XFeeder may retry while the shared resource is still rate-limited.

The code also infers “all of Discord” from the presence of `Retry-After` in one fallback branch rather than consistently using `X-RateLimit-Global`, `X-RateLimit-Scope` and the JSON `global` field. A delay header is not itself a reliable scope identifier.

**Fix:** parse delay and scope separately. For `scope=shared`, honour body `retry_after` even when it exceeds the in-request wait budget; persist a deferred retry instead of falling back to the webhook bucket reset. For global limits, use `X-RateLimit-Global`, `X-RateLimit-Scope: global` and/or body `global`. Never shorten the server's minimum delay. Replace the test that expects 2100 seconds to become 15 seconds with fixtures matching Discord's documented response variants.

This matters because Discord counts ordinary 429s toward its invalid-request limit; repeated early retries can contribute to a temporary API restriction. Shared-scope 429s are treated differently, so scope classification matters.

### P1/P2 — Scrapling output is not bounded by the normal HTTP response limit

**ID:** `SCRAPLING-001` · **Confidence:** confirmed in code; memory impact depends on the remote page.

Evidence: [`scrapling/browser_worker.py`](https://github.com/yhymid/XFeeder/blob/Beta/scrapling/browser_worker.py#L343-L402) turns the complete browser HTML into a JSON response line. [`src/scrapling.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/scrapling.rs#L560-L612) reads that line into an unbounded `String` and parses the full JSON value. The normal reqwest body cap does not cover this child-process protocol.

A large page can therefore cause multiple allocations: browser DOM, Python HTML string, JSON-escaped output, Rust line buffer, parsed JSON and HTML parser structures. A timeout limits duration, not bytes.

**Fix:** define a browser-response byte limit; enforce it in Python before serialization and independently in Rust while reading stdout; use a bounded line reader or length-prefixed protocol; discard the worker on oversized or malformed frames. Test huge HTML, a long JSON line, partial output and a worker that never terminates a line.

### P2 — Dashboard webhook naming can collide with process environment variables

**ID:** `DASHBOARD-001` · **Confidence:** confirmed in code.

Evidence: [`src/config.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/config.rs#L64-L69) loads `.env` and then extends it with process variables, so process variables take precedence. [`src/dashboard/simple.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/dashboard/simple.rs) chooses the next `DISCORD_WEBHOOK_N` by searching only `.env`; dashboard secret status also gives process environment precedence.

If `DISCORD_WEBHOOK_1` exists in the service process environment but not in `.env`, the dashboard chooses that name, writes the pasted webhook to `.env`, and updates config to reference it. At runtime the old process variable still wins. The UI can report a successful connection while the worker keeps using the old webhook.

**Fix:** allocate against both `.env` and process environment; prefer collision-resistant names; resolve the effective value using the worker's precedence after writing; add a regression test with a pre-existing process variable.

### P2 — Dashboard config writes and Undo are not one serialized transaction

**ID:** `DASHBOARD-002` · **Confidence:** strong inference; no concurrent HTTP reproduction was run.

Evidence: [`Server`](https://github.com/yhymid/XFeeder/blob/Beta/src/dashboard.rs) has no config-write mutex. [`ui::store()`](https://github.com/yhymid/XFeeder/blob/Beta/src/dashboard/ui.rs#L592-L613) validates and writes backup/config as separate file operations; backup failure is ignored. [Undo](https://github.com/yhymid/XFeeder/blob/Beta/src/dashboard/simple.rs#L519-L537) checks a revision, then writes config and backup separately.

Each file replacement is atomic, but the read/check/backup/write sequence is not atomic across concurrent requests. Two requests on Tokio's multi-thread runtime can observe the same revision and race to write different full config snapshots. If backup creation fails, a save may still succeed with a stale Undo file. Undo can restore config and then fail while updating the backup, leaving an error response after state has changed.

**Fix:** add one config transaction lock used by every dashboard route that writes config or `.env`. Under the lock, re-read current content, compare revision, validate, write a versioned backup and replace the new file. Treat backup failure as save failure if Undo is promised. Add concurrent-save, save-vs-undo and config-vs-env tests.

### P2 — Failed Discord webhook verification is accepted as successful

**ID:** `DASHBOARD-003` · **Confidence:** confirmed in code.

Evidence: [`src/dashboard/simple.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/dashboard/simple.rs#L2678-L2718) maps `Hook::Failed(_)` to an empty display name and continues writing the webhook into `.env` and config. Only `Hook::Gone` aborts.

A timeout, DNS failure, rate limit or temporary Discord outage is therefore indistinguishable from successful verification.

**Fix:** distinguish `Verified`, `Invalid` and `CouldNotVerify`. Either save with an explicit “verification unavailable” state or ask the user to retry; do not silently claim the hook was verified.

### P2 — Login throttling is global, not per client

**ID:** `DASHBOARD-004` · **Confidence:** confirmed in code.

Evidence: [`Auth::reserve_login()`](https://github.com/yhymid/XFeeder/blob/Beta/src/dashboard.rs#L192-L204) uses one shared ten-attempt-per-minute counter for the whole dashboard process.

When exposed remotely, one client can consume the shared budget and temporarily prevent legitimate users from logging in. This is an availability weakness, not a password bypass.

**Fix:** rate-limit by source address (taking reverse-proxy trust into account), with a separate global safety ceiling.

### P2 — Scrapling session documentation does not match the implementation

**ID:** `SCRAPLING-002` · **Confidence:** confirmed in code and docs.

Evidence: [`browser_worker.py`](https://github.com/yhymid/XFeeder/blob/Beta/scrapling/browser_worker.py#L17-L22) sets `MAX_SESSIONS = 1`; [`src/scrapling.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/scrapling.rs#L560-L579) holds one global worker mutex across request/response; [Scrapling README](https://github.com/yhymid/XFeeder/blob/Beta/scrapling/README.md#L102-L105) says the pool holds four sessions (LRU).

The effective implementation is one browser session and one exchange at a time. A request with different host/options replaces the previous session. This may be a deliberate safety choice. The README in the audited snapshot said four sessions; this documentation-only follow-up corrects it to one. A concurrency setting above one still does not mean parallel browser requests.

**Fix:** document the single-session/single-request behavior, expose the effective limit in diagnostics, and only add multiple workers after measuring memory and session isolation.

### P2 — Unchanged-body normalization can suppress legitimate feed changes

**ID:** `FEED-001` · **Confidence:** code patterns confirmed; impact depends on feed content and `SkipUnchangedBody`.

Evidence: [`src/essence.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/essence.rs#L22-L86) removes volatile fields with regexes over raw response text. The YouTube branch uses `host.ends_with("youtube.com")`; host extraction does not normalize the URL or enforce a label boundary.

Two risks:
- `notyoutube.com` and `evil-youtube.com` also match. Their Atom `<updated>` and media statistics can be removed as if they were YouTube counters.
- JSON counter regexes run over raw JSON, not parsed object keys. A matching substring inside an escaped text value can be removed just like a real counter field.

With `SkipUnchangedBody` enabled, a meaningful content change can hash as unchanged.

**Fix:** parse and normalize the URL host; match `youtube.com` or a dot-delimited subdomain only. For JSON, parse the document and remove known volatile object properties at known paths; never regex-rewrite arbitrary string values. Add tests for `notyoutube.com`, uppercase hostnames and escaped JSON strings.

### P2 — Scheduler groups unrelated multi-label public suffixes

**ID:** `SCHEDULER-001` · **Confidence:** confirmed design behavior; performance impact depends on feed mix.

Evidence: [`src/ahead.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/ahead.rs#L149-L164) treats `a.co.uk` and `b.co.uk` as one site by taking the last two labels.

Those are different registrable domains. The same over-grouping affects `com.au`, `co.jp`, `com.br`, `org.uk`, etc. Unrelated feeds can share one scheduler lock and unnecessarily serialize.

**Fix:** use a Public Suffix List implementation if registrable-domain grouping is intended. If conservative politeness is preferred without a PSL dependency, group by exact host and document the trade-off.

### P2 — SteamCMD password can remain in a temporary file after an ungraceful kill

**ID:** `STEAM-001` · **Confidence:** lifecycle behavior confirmed; exposure depends on host/service UID.

Evidence: [`src/steam_pics.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/steam_pics.rs#L1386-L1412) writes a mode-0600 runscript containing the password and removes it in `Drop`; [the process wait](https://github.com/yhymid/XFeeder/blob/Beta/src/steam_pics.rs#L1471-L1485) is bounded by a timeout.

The design avoids putting the password on the command line. But `Drop` does not run after SIGKILL, power loss or a kernel crash, so the plaintext runscript can remain in the temp directory. Mode 0600 limits access to the service UID, but residue can persist.

**Fix:** use a private per-run directory with startup cleanup/age checks, or a file-descriptor/memfd mechanism if SteamCMD accepts it. Add a kill-before-drop recovery test.

### P2 — SteamCMD output is collected without a byte limit

**ID:** `STEAM-002` · **Confidence:** confirmed in code.

Evidence: [`src/steam_pics.rs`](https://github.com/yhymid/XFeeder/blob/Beta/src/steam_pics.rs#L1471-L1485) uses `child.wait_with_output()` and materializes stdout as a full string. The timeout limits time, not output size.

**Fix:** stream stdout/stderr, retain only the bytes/sections required by the parser, impose a hard output cap and report truncation as a controlled error.

### P2 — Undo does not revert all side effects of connecting a webhook

**ID:** `DASHBOARD-005` · **Confidence:** confirmed in code.

Evidence: [`connect()`](https://github.com/yhymid/XFeeder/blob/Beta/src/dashboard/simple.rs#L2707-L2732) writes the webhook secret to `.env` before updating config. [Undo](https://github.com/yhymid/XFeeder/blob/Beta/src/dashboard/simple.rs#L519-L537) restores only config and its backup.

The new secret remains in `.env` after Undo, even though config no longer references it. This contradicts the “Undo for every change” wording and leaves orphaned credentials.

**Fix:** make config and env updates transactional, or explicitly scope Undo to config-only and provide secret cleanup. A failed config save should remove a newly added unused secret where safe.

### P3 — Documentation mismatches found and corrected

**ID:** `DOCS-001` · **Confidence:** confirmed; documentation-only follow-up completed.

At the audited Beta snapshot:
- Scrapling docs said Python 3.10+, while `requirements.lock.txt` says Python 3.11+.
- Scrapling docs said four sessions; code sets `MAX_SESSIONS = 1`.
- Async notes said a slow feed stops counting against the limit after ten seconds; `src/ahead.rs` sets `PATIENCE = 3` seconds.
- README's “Never posts twice” wording was stronger than the delivery model can guarantee.

The accompanying documentation-only commits align the English and Polish Scrapling guides with Python 3.11+ and the single-session implementation, correct the async notes to three seconds, and qualify the README delivery claim. No runtime code was changed.

### P3 — Dependency integrity and advisory policy need a deliberate review

**ID:** `SUPPLY-001` · **Confidence:** configuration confirmed; hardening recommendation.

- `scrapling/requirements.lock.txt` pins Python package versions but contains no package hashes. Docker installs the list with `pip install --no-deps`. Pinning versions does not bind downloads to expected artifact hashes.
- `deny.toml` runs advisory and source checks, but does not configure a license allowlist or duplicate/banned-crate policy.
- `deny.toml` has a broad ignore for `RUSTSEC-2026-0543` affecting chrono. The lockfile resolves chrono 0.4.46 and the rationale says no defect is known; this is a consciously accepted advisory, but the ignore remains active for future versions too.

**Fix:** hash-lock Python dependencies; decide whether license/duplicate dependency checks are required; make advisory ignores version-scoped or time-bounded; retain `Cargo.lock` and `--locked` builds.

---

## 5. Security and reliability strengths

The following decisions are worth preserving:
- Standard HTTP has explicit deadlines, response-size limits and concurrency controls.
- The direct public resolver rejects empty or mixed public/private DNS answer sets and returns validated addresses to reqwest.
- Redirects are checked; feed-derived URLs have a separate checked path.
- State writes use private permissions and atomic replacement; corrupted delivery history is treated more conservatively than an empty history.
- The send journal is written before a POST and is designed to represent ambiguous outcomes across crashes.
- POSTs are not blindly retried after an unanswered request.
- Delivery history is separated by channel and destination.
- Scrapling is optional and isolated in a child process group; cancellation can discard the worker/browser group.
- Dashboard requests have a body limit, Host/Origin checks, SameSite=Strict HttpOnly session cookie, CSP and password protection for non-loopback exposure.
- Dashboard secrets are masked; SteamCMD passwords are not placed on the process command line.
- The service has systemd readiness/watchdog support and a health subcommand.
- Docker images separate the minimal Rust runtime from optional browser and SteamCMD dependencies.

## 6. Trust boundaries and uncertainties

### Scrapling custom actions are arbitrary Python code

`pageAction` and `pageSetup` accept Python source or a file path. The worker executes that source with Python `exec()`; it is not sandboxed. This is a powerful extension point, not automatically a vulnerability when only a trusted operator edits config. However, anyone who can edit the relevant config or use the dashboard's raw config editor effectively has code-execution authority as the XFeeder service account and can read that account's environment and files. The docs should say this plainly.

### Proxy-backed public-only enforcement

The DNS rebinding concern is conditional on the configured proxy resolving the hostname independently. A local proxy with its own strict policy may be safe; a remote or unrestricted proxy may not be. This needs a controlled integration test before assigning exploitability to a specific deployment.

### Feed-body normalization

The false-positive YouTube host match and raw JSON regex are visible in source. Whether they suppress a real update depends on feed content and the active `SkipUnchangedBody` path. Add regression fixtures before changing normalization rules.

### Dashboard concurrency

The write sequences are not guarded by a config transaction lock in the reviewed server structure. The lost-update scenario is a strong inference from Tokio multi-thread request handling, but it was not reproduced because no project commands or runtime tests were run.

### Not performed

This audit did not run `cargo test`, `cargo check`, `cargo clippy`, release builds, CI, Docker builds, benchmarks, the dashboard or worker. It did not make live Discord, Telegram, Steam, GitHub or Cloudflare requests, run fuzz/load/soak/DNS-rebinding tests, or inspect production logs. Historical benchmark notes and CI definitions were read, not independently executed.

---

## 7. Recommended remediation order

### P1 — before expanding features
1. Make corrupt/unreadable send journals fail closed; never silently clear them.
2. Replace the IPv6 public-address heuristic with IANA-derived prefix tests.
3. Close the proxy-backed DNS re-resolution gap or disable that path for untrusted content.
4. Rework Discord 429 parsing so shared/global/per-route scopes are separate and delays are never shortened.
5. Add a byte cap to Scrapling's worker protocol and HTML result.

### P2 — dashboard and correctness
6. Allocate webhook environment names against both process and file environments.
7. Serialize config and env writes/Undo under one transaction lock.
8. Do not display a verified connection when webhook verification failed.
9. Rate-limit login per client, with a separate global ceiling.
10. Fix volatile-body host matching and replace raw JSON regex normalization with parsed-field handling.
11. Make scheduler site grouping public-suffix-aware or use exact-host grouping.
12. Bound SteamCMD output and clean up temporary credential files after ungraceful termination.
13. Make webhook Undo include secret changes or clearly state it restores config only.

### P3 — hardening and docs
14. Align Scrapling Python/session docs and async patience values with source.
15. Qualify “Never posts twice” as per-destination deduplication plus explicit ambiguous-send handling.
16. Hash-lock Python dependencies and decide on license/duplicate dependency policy.
17. Add a versioned, machine-readable security and reliability regression matrix.

## 8. Regression test plan (proposed, not run)

| Area | Case | Expected result |
|---|---|---|
| Send journal | Missing file | Empty journal; normal startup |
| Send journal | Truncated/malformed JSON | Quarantine and block sending; do not treat as empty |
| Send journal | Permission denied / oversized | Explicit unsafe-state error |
| Public-only IPv6 | `3fff::/20`, `2001:2::/48` | Rejected |
| Public-only IPv6 | Globally reachable special-purpose exceptions | Explicit registry-driven result |
| Proxy.Content | DNS answer changes before proxy resolution | Proxy policy rejects or connection is pinned |
| Discord | Shared scope with long body delay and shorter webhook reset | Defer until shared deadline |
| Discord | Body-only `retry_after: 2100` | Do not reduce to 15 seconds |
| Discord | Global and route 429 fixtures | Correct scope; only global pauses all destinations |
| Scrapling | Oversized JSON line | Abort/discard worker at configured cap |
| Dashboard | Process env already defines `DISCORD_WEBHOOK_1` | New secret uses a different effective key |
| Dashboard | Two simultaneous edits | One commits; stale writer gets conflict |
| Dashboard | Save and Undo race | No lost update or partial transaction |
| Dashboard | Webhook verification timeout | “Verification unavailable”; not “verified” |
| Dashboard auth | One source exhausts login budget | Other clients can still authenticate |
| Feed body key | `notyoutube.com` Atom feed changes `updated` | Change remains visible |
| Feed body key | Escaped JSON text contains `"votes_up":1` and changes | Text change remains visible |
| Scheduler | `a.co.uk` and `b.co.uk` | Independent groups unless PSL policy says otherwise |
| SteamCMD | Very large stdout | Bounded memory and controlled error |
| SteamCMD | SIGKILL during runscript | No persistent credential residue after recovery |

## 9. External references

- [Discord rate limits](https://docs.discord.com/developers/topics/rate-limits) — retry delay units, route/global/shared scopes and invalid-request handling.
- [IANA IPv6 Special-Purpose Address Registry](https://www.iana.org/assignments/iana-ipv6-special-registry) — globally reachable classification and special-purpose prefixes.
- [RFC 9637](https://www.rfc-editor.org/rfc/rfc9637.html) — `3fff::/20` documentation prefix.
- [OWASP SSRF Prevention Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html) — DNS rebinding and connecting only to validated addresses.
- [GitHub Actions: skipping workflow runs](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/skip-workflow-runs) — `[skip ci]` behavior for push/pull_request events.

---

**Bottom line:** Beta has a strong architecture and many thoughtful safety mechanisms, but the send journal, public-only address policy and Discord 429 handling deserve immediate attention. Dashboard and Scrapling findings are the next tier. No code was changed and no project command or CI workflow was run during this audit.


---

## 10. Research addendum — 2026-12-31

This addendum extends the static findings above after comparing the current `Beta` implementation with the live IANA special-purpose registries and current protocol guidance. It does not represent runtime reproduction.

### NET-002 refinement — IPv6 classification misses additional non-global prefixes

**Severity:** P1 · **Confidence:** confirmed from source and registry.

The current `is_public_ip()` implementation in `src/http.rs` accepts nearly every IPv6 address whose first segment falls inside `2000::/3`, except `2002::/16`, `2001:0000::/32`, and `2001:db8::/32`.

That heuristic is too broad. The current IANA IPv6 registry explicitly marks several prefixes inside that accepted range as not globally reachable, including:

- `2001:2::/48` — benchmarking.
- `2001::/23` — IETF protocol assignments, with more-specific exceptions that must be handled carefully.
- `3fff::/20` — documentation (RFC 9637).
- `5f00::/16` — Segment Routing SIDs.

The code's current exclusions do not reject these prefixes. The `2001::/23` entry is especially important: IANA marks the aggregate as not globally reachable unless a more-specific allocation applies. A correct implementation must use longest-prefix semantics and preserve the explicit globally-reachable exceptions; simply rejecting the whole aggregate would also block valid exceptions.

There are also conservative false positives in IPv4: the implementation rejects all of `192.0.0.0/24`, while IANA lists `192.0.0.9/32` and `192.0.0.10/32` as globally reachable exceptions. This is an availability/compatibility issue rather than an SSRF bypass.

**Recommendation:** generate or maintain a table from the IANA IPv4 and IPv6 special-purpose registries, apply longest-prefix matching, and add tests for both non-global entries and more-specific global exceptions. Make registry updates reviewable and versioned; do not infer public reachability from the broad `2000::/3` allocation alone.

### NET-003 refinement — proxy-backed DNS validation is a TOCTOU boundary

**Severity:** P1 when `Proxy.Content` is enabled for untrusted feed-derived URLs · **Confidence:** source-confirmed mechanism; exploitability depends on proxy behavior.

The direct `Way::Public` path uses `PublicResolver`, which resolves the name, rejects the whole answer set if any address is non-public, and returns those checked socket addresses to reqwest.

The `Way::Checked` path is materially different:

1. `ask_checked()` calls `check_public()`, which resolves the hostname locally and checks the returned addresses.
2. The request is then sent using a reqwest client configured with the proxy.
3. The proxy receives the hostname and may perform its own DNS resolution when it opens the upstream connection.

The source comment in `Way::Checked` explicitly acknowledges that the proxy looks up the name by itself. Therefore the locally validated DNS answer is not necessarily the address the proxy connects to. If the proxy's resolver sees a changed answer, local validation alone does not pin the destination.

This is the DNS time-of-check/time-of-use pattern described by OWASP. The concern is conditional: a proxy that independently enforces the same destination policy can mitigate it; an unrestricted proxy may not.

**Recommendation:** enforce the public-address policy at the proxy's actual upstream connection point, or connect to a pinned validated IP while preserving the original Host header and TLS SNI. Reapply the policy on every redirect and retry. If the proxy cannot provide that guarantee, disable `Proxy.Content` for untrusted feed-derived URLs rather than describing the path as fully protected.

### DISCORD-001 refinement — shared 429 example demonstrates the shortened retry

**Severity:** P1 · **Confidence:** confirmed from source and official Discord example.

The official Discord rate-limit documentation includes a shared-resource 429 with:

- `X-RateLimit-Scope: shared`
- `Retry-After: 1337`
- JSON `retry_after: 1336.57` seconds
- `X-RateLimit-Reset-After: 64.57` seconds for the webhook's own bucket.

In the current code, `channel_full()` sees the shared wait exceeds the 60-second in-request limit and declines to handle it. `discord_wait()` then checks `X-RateLimit-Reset-After` first and returns 64.57 seconds, without considering that the shared resource's required retry delay is over 22 minutes. The caller consequently records a much shorter path-level cooldown and may retry while the shared resource is still limited.

The body-only fallback is also capped at 15 seconds, although Discord documents `retry_after` as seconds. The shared-resource case must not be reduced to the webhook bucket's reset time.

**Recommendation:** parse 429s by scope before selecting a delay. For `shared`, use the shared resource's `Retry-After` / body `retry_after` deadline and do not replace it with a shorter route-bucket reset. For `user` and `global`, apply the corresponding route/global rules. Treat the documented values as seconds and retain a bounded maximum wait by deferring the destination, not by retrying earlier than requested.

### Evidence and external references added

- [IANA IPv6 Special-Purpose Address Registry](https://www.iana.org/assignments/iana-ipv6-special-registry) — current entries and the `Globally Reachable` column; updated 2025-10-09.
- [IANA IPv4 Special-Purpose Address Registry](https://www.iana.org/assignments/iana-ipv4-special-registry) — globally reachable exceptions in `192.0.0.0/24`; updated 2026-12-08.
- [RFC 9637](https://www.rfc-editor.org/rfc/rfc9637.html) — IPv6 documentation prefix `3fff::/20`.
- [Discord rate limits](https://docs.discord.com/developers/topics/rate-limits) — the official shared-resource 429 example and the meaning/units of `Retry-After`, `retry_after`, `X-RateLimit-Reset-After`, and `X-RateLimit-Scope`.
- [OWASP SSRF Prevention Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html) — validation must be bound to the address actually used for the connection; a second DNS lookup can bypass validation.
- [Rust `BufRead` documentation](https://doc.rust-lang.org/stable/std/io/trait.BufRead.html) — unbounded `read_until`/line-oriented reads can accumulate attacker-controlled input until delimiter or EOF.

**Validation status:** source and documentation review only. No project command, test, build, CI workflow, proxy exploit, or live Discord request was run.


---

## 11. Research addendum — parser resource bounds and build/deployment hardening

### STEAMNET-001 — protobuf field-count amplification inside the 64 MiB message limit

**Severity:** P2 · **Confidence:** source-confirmed allocation pattern; practical peak memory not benchmarked.

The Steam WebSocket parser caps a single frame and the assembled WebSocket message at `LARGEST = 64 MiB`. Gzip expansion is also bounded to `LARGEST + 1`. Those are useful protections, but the protobuf decoder adds a separate allocation-amplification boundary:

- `Fields::read()` walks the decoded byte slice and pushes every field into a `Vec<(u32, Field)>`.
- There is no explicit maximum field count or decoded-field allocation budget.
- Protobuf scalar fields can be represented by very small tag/value pairs. A message near the 64 MiB input cap can therefore create tens of millions of vector entries, whose in-memory representation is materially larger than the encoded bytes.
- `Fields::ids()` also expands packed repeated fields into a new `Vec<u32>` without an explicit item-count cap.

This means the byte cap does not by itself bound parser memory to 64 MiB. A malformed or compromised upstream Steam endpoint could potentially cause substantial memory amplification before semantic validation rejects the message. This is a remote-input robustness concern, not evidence that Steam currently sends such a message.

**Recommendation:** add a shared decode budget: maximum field count, maximum repeated-item count, maximum nesting depth, and a conservative allocation budget. Reject before pushing more entries. Consider iterating fields without materializing the full vector where possible. Add adversarial fixtures with many tiny scalar fields, packed repeated values, deeply nested MULTI messages, and maximum-size compressed input.

### BUILD-001 — Docker build inputs are mutable and not fully reproducible

**Severity:** P3 · **Confidence:** confirmed from Dockerfile/workflow.

The Dockerfile uses floating image tags such as `rust:1-trixie`, `python:3.14-slim-trixie`, and `distroless/static-debian13:nonroot`. The build also installs current APT packages without version pins. Rebuilding the same Beta commit later can therefore use different base-image digests and OS package versions. The Rust dependencies are better constrained by `Cargo.lock` and `--locked`; the Python dependency file pins versions but not hashes.

This is not automatically unsafe: mutable tags make security updates available on rebuild. It does mean the exact artifact cannot be reconstructed from the Git commit alone.

**Recommendation:** record the resolved base-image digests and build metadata for every release; use Dependabot or an equivalent update process to refresh pins deliberately; consider digest-pinning production release builds while retaining a scheduled update PR; hash-lock Python wheels; publish SBOM/provenance and verify them on consumption.

### DEPLOY-001 — systemd example has only baseline sandboxing

**Severity:** P3 · **Confidence:** configuration confirmed; hardening opportunity, not a demonstrated exploit.

The worker service example sets a dedicated `User=`/`Group=`, `UMask=0077`, and `NoNewPrivileges=true`. It does not currently set filesystem, device, syscall, address-family, or resource controls such as `ProtectSystem=`, `ProtectHome=`, `PrivateTmp=`, `PrivateDevices=`, `RestrictAddressFamilies=`, `SystemCallArchitectures=`, `MemoryMax=`, or `TasksMax=`.

The application processes untrusted feed content and may optionally launch Python/Chromium and SteamCMD. A dedicated service account is a strong baseline, but a compromised parser, browser, or native dependency would still inherit the service account's accessible filesystem and network permissions.

**Recommendation:** provide a separately documented hardened systemd profile and validate it against each optional feature. Start with read-only system paths, a narrowly writable `StateDirectory`, private temporary storage, a task/memory ceiling, and only the socket families actually needed. Do not copy a blanket restrictive profile without testing DNS, Chromium, SteamCMD, and dashboard journal access.

### DELIVERY-002 — Telegram 429 handling is consistent with the Bot API contract

**Status:** no defect found in the reviewed path.

Unlike the Discord shared-resource handling, Telegram's delivery path reads `parameters.retry_after` as an integer number of seconds, falls back to the HTTP `Retry-After` header, waits up to 60 seconds inside one send, and defers longer waits to a later check. The official Bot API documents `retry_after` as an integer number of seconds. The code also avoids retrying unanswered requests, where the delivery outcome may be ambiguous.

This is a positive control to preserve. The remaining caveat is operational: retries are bounded to three attempts, so repeated short 429s return an error rather than looping forever.

### SUPPLY-002 — CI and release workflow controls worth preserving

The workflow review found several good supply-chain controls:
- GitHub Actions are pinned to full commit SHAs rather than mutable action tags.
- Checkout uses `persist-credentials: false`.
- CI and advisory workflows request read-only repository permissions.
- The advisory workflow verifies the downloaded `cargo-deny` archive against a SHA-256 value.
- The Docker workflow publishes an SBOM and BuildKit provenance (`mode=max`).
- The release workflow creates a draft release and a SHA-256 checksum file rather than silently publishing a release.

These controls reduce action substitution and improve artifact traceability. They do not compensate for mutable Docker base-image tags, missing Python package hashes, or the absence of a consumer-side provenance verification policy.

### Additional source references

- [Tokio `Child::wait_with_output`](https://docs.rs/tokio/latest/tokio/process/struct.Child.html) — captures stdout and stderr into an `Output`; supports the SteamCMD unbounded-capture finding.
- [Python subprocess documentation](https://docs.python.org/3/library/subprocess.html) — explicitly notes that captured communication data is buffered in memory.
- [Docker reproducible builds](https://docs.docker.com/build/building/reproducible-builds/) — recommends pinning base images by digest and deterministic build inputs.
- [Docker build best practices](https://docs.docker.com/build/building/best-practices/) — mutable tags and digest pinning trade-offs.
- [systemd.exec](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html) — service sandboxing and resource-control directives.
- [Chromium security for agents](https://chromium.googlesource.com/chromium/src/+/HEAD/docs/security/security-for-agents.md) — Chromium's sandbox must remain enabled; do not solve container issues by disabling it.
- [Telegram Bot API](https://core.telegram.org/bots/api) — `ResponseParameters.retry_after` contract.

**Validation status:** static source/configuration review only. No build, test, CI, Docker build, benchmark, systemd launch, Steam connection, or live Telegram request was run.


### RELEASE-001 — release tag input is not cross-checked against Cargo package version

**Severity:** P3 · **Confidence:** confirmed from workflow source.

The manual release workflow accepts an arbitrary `inputs.version`, checks that the binary's `--version` matches `Cargo.toml`, and checks that the supplied input has a matching changelog heading when generating notes. It does not assert that the supplied release/tag version matches the package version embedded in the binary.

The Docker publishing workflow likewise validates its supplied tag against a changelog heading, but does not compare it with `Cargo.toml`. It builds the image from the checked-out source and tags it with the supplied version. Consequently, a maintainer can accidentally publish a release or image whose GitHub/GHCR version label disagrees with `xfeeder --version` and the package metadata. This is a release-process integrity issue, not a runtime vulnerability.

**Recommendation:** add one shared release preflight that parses the intended release heading and `Cargo.toml` version, normalizes the project's version convention (for example `3.1` vs `3.1.0`), and fails closed on mismatch. Apply the same guard to both binary and Docker release workflows; print the resolved tag, package version, commit SHA, and changelog heading before publishing.


---

## 12. Research addendum — parser object amplification and untrusted markup boundaries

### PARSE-001 — response-byte limits do not bound parsed-feed memory or entry fan-out

**Severity:** P2 · **Confidence:** source-confirmed allocation paths; peak memory and exploitability not benchmarked.

The managed HTTP layer defaults maxResponseBytes to 16 MiB (configurable up to 256 MiB) and enforces the limit while reading the response body. That is a useful transport boundary, but the parser layer has no corresponding per-document node, attribute, entry, or aggregate allocation budget.

The source review found several separate materialization paths:

- Body::new attempts to deserialize a complete JSON document into a serde_json::Value whenever the response begins with { or [.
- xml_doc parses the entire XML body into a recursive Value tree. xmltree::parse limits nesting to 256, but does not cap total elements, attributes, siblings, aggregate text, or total nodes. attach stores repeated siblings in arrays.
- parse_rss collects every regex-matched <item> or <entry> block into a vector, builds a second vector of plain entries, clones the candidate items for identity calculation, and builds further identity vectors.
- The JSON Feed and XML/Atom paths likewise map all parsed entries into complete vectors before the common finish/deduplication path.
- The configurable `JsonLists` path adds another layer: `json_list::parse` first builds a `Vec<Item>` for every array element or object member (lines 417–446), then applies `entries.take(max)` only after mapping the selected output fields (lines 455–526). Its `maxItems` value is therefore an output cap, not a cap on the input list traversal or the temporary `Item` vector.

A response that is within the byte cap can therefore expand into a much larger in-memory graph of maps, vectors, strings, and per-entry allocations. A wide XML document containing many tiny empty elements is a particularly direct way to amplify object overhead despite staying below the transport limit. The configurable 256 MiB upper bound increases the possible input size further. Multiple concurrent feed checks can multiply the peak.

This is a robustness/availability concern from untrusted remote feed content, not a demonstrated remote code execution issue. The current XML parser's depth limit is a positive control, but it does not bound breadth.

**Recommendation:**
1. Introduce a shared per-feed parse budget: maximum total nodes, attributes, entries, aggregate decoded text, and estimated allocation/working-set bytes.
2. Enforce the budget during parsing, before allocating or appending the next node/entry; do not rely only on a post-parse count.
3. Add a configurable hard ceiling for maxResponseBytes that is appropriate for the deployment, and separately cap decompressed/decoded and parser-materialized data.
4. Avoid cloning whole entry vectors for identity comparison; compute identities incrementally or retain only the minimal data required.
5. Consider a streaming XML/JSON entry path for large feeds, with a bounded number of entries retained for deduplication and delivery.
6. Add adversarial fixtures for wide XML, huge attribute counts, many tiny JSON Feed items, and RSS with very many short <item> blocks; measure peak RSS as well as parser latency.

### XML-001 — XML depth is bounded, but the XML parser's other resource dimensions are not

**Severity:** P2 · **Confidence:** confirmed from src/xmltree.rs.

The custom XML-to-JSON conversion has a clear MAX_DEPTH = 256 guard and uses quick_xml events, which avoids building a generic DOM inside the XML library. However, each open element still accumulates attributes, child maps, text, and repeated-child arrays into owned Rust/Serde values. There is no global node or attribute counter, and no maximum aggregate text length inside the parser itself.

The parser ignores non-element events it does not need, including the document-type event, and its own entity handling does not perform external resource resolution. No XXE/network/file-resolution path was identified in this implementation. Do not label this parser XXE-vulnerable based on the presence of XML alone. The actionable issue is breadth/allocation amplification described in PARSE-001.

**Recommendation:** preserve the current no-external-resolution behavior; explicitly document and test rejection/handling of DOCTYPE and unknown entities, and add total-node/attribute/text budgets in addition to the existing depth guard.

### MARKUP-001 — XML-to-HTML conversion preserves feed-supplied attributes; audit the final rendering contract

**Severity:** P3 · **Confidence:** conversion behavior confirmed; no exploitable output injection established.

For Atom XHTML and markup embedded as XML elements, xmltree::as_html rewrites element names and self-closing tags into HTML-like strings. It preserves the original attribute text rather than applying a destination-specific HTML allowlist. That output then flows into the shared HTML/text conversion path.

The reviewed Discord rich-text conversion extracts anchor labels and href values and turns them into Discord Markdown links; Telegram uses its own escaped/template path. No browser-rendered dashboard sink for the feed body was established in this pass, and this finding is not a confirmed XSS. Nevertheless, preserving arbitrary source attributes is broader than the downstream consumers need and makes the safety contract depend on every later parser staying correct.

**Recommendation:** convert only the semantic elements and attributes actually required by XFeeder (for example, anchor href and image src/alt), discard event-handler/style/srcdoc and unknown attributes at the XML-to-HTML boundary, and validate link schemes before emitting Markdown links. Add malicious Atom XHTML fixtures with event-handler attributes, srcdoc, unusual URL schemes, malformed quoting, and nested markup. Keep text output encoded for its final destination; HTML encoding alone is not a substitute for URL-scheme validation.

### Positive check — no external XML entity resolver found

The XML parser uses quick_xml::Reader and handles general references through XFeeder's own entity lookup. The inspected code does not invoke a filesystem/network resolver for external entities. This is a useful distinction: OWASP's XXE guidance focuses on parsers that resolve external entities, while still recommending explicit DTD/entity policy and independent resource limits. Preserve the absence of external resolution as a security invariant.

### Additional source references

- [OWASP XML External Entity Prevention Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/XML_External_Entity_Prevention_Cheat_Sheet.html) — disable DTD/external entity resolution where unnecessary; independently bound untrusted XML input and decompressed data.
- [OWASP XML Security Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/XML_Security_Cheat_Sheet.html) — entity expansion and resource exhaustion can occur even when external network access is blocked.
- [quick-xml documentation](https://docs.rs/quick-xml/latest/quick_xml/) — streaming pull-reader API is suitable for large XML documents; callers remain responsible for event processing and buffer/resource bounds.
- [OWASP Cross Site Scripting Prevention Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.html) — output encoding must match the final context; HTML encoding does not validate URL schemes or protect other contexts.

**Validation status:** static source and documentation review only. No project command, test, build, benchmark, fuzz run, CI workflow, or live feed request was run.


### PARSE-002 — page-list extraction materializes every JSON-LD script and candidate before the output cap

**Severity:** P2 · **Confidence:** confirmed from `src/ld.rs` and `src/page_list.rs`; resource impact not benchmarked.

The page-list feature has output limits, but those limits are applied after substantial parsing and collection:

- `ld::in_page(source)` iterates every `<script type="application/ld+json">` block and deserializes each complete block into a `serde_json::Value`.
- `page_list::parse` collects the entire iterator into `let all: Vec<Value>`.
- `longest(&all, ...)` recursively explores candidate arrays/objects (with a depth limit of 12), constructs candidate lists, groups items by type, and materializes/deduplicates candidate URLs.
- Only after this work does the final page-list result apply `entries.take(MAX_ITEMS)` (200 items).

The 200-item result cap therefore does not bound the JSON-LD script count, total parsed JSON values, candidate item count, or temporary vectors. A page can advertise a very large list in JSON-LD and force the worker to parse and retain it even though only 200 entries can ever be returned. This is distinct from the XML/RSS parser path: it is a specific HTML/JSON-LD fan-out issue.

The HTML page-list and link-list paths also build a complete `scraper::Html` document before their output/selection limits can help. `page_links` limits selected links to 3,000 and returned entries to 60; `page_list` returns at most 200; these are useful output limits, not pre-DOM input budgets. `html_too_deep` bounds nesting, not the number of siblings, tags, attributes, or aggregate text.

**Concurrency context:** the network configuration defaults `maxConcurrentRequests` to unset and `networkFriendlyMode` to false; the HTTP semaphore is therefore absent unless explicitly configured (or friendly mode is enabled). The application scheduler separately clamps concurrent channels to 1–8, which is a positive outer bound, but several channels can still parse wide documents concurrently. This multiplies peak memory; it does not make the parser issue independently exploitable.

**Recommendation:**
1. Count JSON-LD script blocks and cumulative script bytes before deserializing; reject or skip after a conservative budget.
2. Bound total JSON-LD nodes, object members, array elements, string bytes, and traversal work while parsing, not only after building `Value`.
3. Make `longest` stop once its candidate budget is exhausted and avoid building all intermediate list vectors when only the longest bounded list is needed.
4. Apply an explicit HTML node/attribute/text budget or a bounded streaming extraction strategy before creating the full DOM.
5. Keep output caps, but name them accurately as output limits rather than parser/resource limits.
6. Add fixtures with many tiny JSON-LD scripts, a single huge `ItemList`, deeply nested `@graph` structures, and very wide HTML sibling trees. Measure peak RSS and worst-case latency under the maximum channel concurrency.

**Validation status:** static source review only; no generated adversarial input, benchmark, fuzzing, test, build, or runtime request was executed.


---

## 13. Research addendum — OPML import fan-out and parser CPU complexity

### OPML-001 — OPML feed deduplication is quadratic and has no feed-count ceiling

**Severity:** P2 · **Confidence:** source-confirmed algorithm; practical request latency and maximum feed fan-out not benchmarked.

Evidence: `src/opml.rs` sets `MAX_LEN = 2 * 1024 * 1024` (lines 8–10), then `feeds()` parses every `outline` event and appends each new `xmlUrl` to a `Vec<String>` (lines 45–87). Before each append it runs `out.iter().any(|u| u == url)` (line 74). There is no explicit maximum number of outlines or unique feeds.

This creates two related costs from one bounded OPML document:

- **Quadratic duplicate detection:** for mostly unique URLs, the nth accepted URL compares against all earlier URLs. The total comparison count grows approximately as (n(n-1)/2), rather than expected linear time.
- **Unbounded import fan-out:** the 2 MiB byte ceiling is not a feed-count ceiling. A compact document can carry a large number of short `xmlUrl` values, which are all retained in the output vector and then offered to the channel-import flow. The dashboard request body is independently capped at 2 MiB, but that only limits bytes, not the number of records or the amount of subsequent work.

The import is an authenticated dashboard operation, so this is not an unauthenticated remote attack. It is still an avoidable CPU/memory amplification path for a user who can submit an import (or for an operator who imports an unexpectedly large feed collection). Repeated imports also have no per-import feed-count budget visible in the OPML parser itself.

**Recommendation:**
1. Replace the repeated linear scan with a `HashSet<String>` (or equivalent) while preserving the original order in the output vector.
2. Add a conservative maximum number of parsed `outline` records and maximum number of unique feed URLs; stop parsing as soon as either limit is exceeded.
3. Validate each candidate URL before retaining it, and report rejected/unsupported schemes and count limits explicitly.
4. Put a cap on the total feeds accepted into one channel, not only on the OPML document size.
5. Add adversarial fixtures for thousands of unique short URLs, duplicate-heavy documents, nested outlines, malformed XML, and the exact boundary values. Measure parse time and resulting config size; do not rely on the 2 MiB body cap as a substitute for record limits.

**Positive controls:** OPML input has a hard byte limit, is parsed with an event-based `quick_xml::Reader`, and export escapes XML attribute values. The XML parser does not resolve external entities in the reviewed implementation. Preserve those controls when adding count limits.

### Additional source references

- [OWASP XML Security Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/XML_Security_Cheat_Sheet.html) — small or malformed XML inputs can consume disproportionate CPU; large documents can exhaust resources through buffering, parsing, and application processing.
- [OWASP Web Service Security Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Web_Service_Security_Cheat_Sheet) — apply CPU, memory, throughput, and concurrent-request limits; validate recursive and oversized XML payloads.
- [quick-xml documentation](https://docs.rs/quick-xml/latest/quick_xml/) — the pull-reader API supports streaming, but the application must still bound event processing and its own retained collections.
- [OWASP File Upload Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html) — size limits should be combined with processing limits and authorization controls for user-supplied files/imports.

**Validation status:** static source review only. No OPML fixture was generated, no import was submitted, and no benchmark, test, build, CLI, or CI workflow was run.


---

## 14. Delivery formatting and notification-safety cross-check

This is a positive-control review, not a newly confirmed vulnerability.

### DELIVERY-003 — mention suppression is destination-specific and explicitly configured

**Status:** positive source finding; preserve as a security invariant.

The reviewed delivery paths implement distinct protections for each destination:

- **Discord:** `deliver::with_mention` always writes `allowed_mentions`. It uses the configured allow-list only when the caller says the post is a new notification; otherwise it applies the silent mention policy. This is important because Discord's documented default for ordinary messages and incoming webhooks parses users, roles and everyone mentions when `allowed_mentions` is omitted.
- **Slack:** `hooks::quiet` inserts a zero-width space after mention introducers and the Slack-specific escape function encodes `&`, `<` and `>` before the attachment text is sent.
- **Mattermost:** the same quieting step neutralizes `@name`, `@channel`, `@here` and `@all`-style text; the module also explicitly handles `<!channel>`, `<!all>`, `<@U…>` and `<users/all>` forms.
- **Telegram:** generated link URLs are HTML-escaped before insertion into `<a href>` attributes; text formatting follows its own Telegram-specific conversion path rather than reusing raw HTML attributes.

This is consistent with the platform guidance: Discord's `allowed_mentions` controls which mentions are parsed, while HTML/Markdown output must be encoded for the actual destination context and URL-bearing attributes need scheme validation in addition to escaping.

**Regression cases worth preserving:**
1. `@everyone`, `@here`, `@channel`, user/role mentions and Slack/Mattermost special mention syntax in feed titles, snippets, authors, categories and template values.
2. Mention suppression on edits, rerenders, digests and non-new posts, not only the ordinary new-entry path.
3. URLs containing quotes, ampersands, angle brackets, encoded delimiters and non-HTTP schemes in Telegram links.
4. Confirm that only explicitly configured Discord mentions can notify; omission of `allowed_mentions` must never become an accidental fallback.

**External references:**
- [Discord message resource — Allowed Mentions Object](https://github.com/discord/discord-api-docs/blob/main/developers/resources/message.mdx) — documents the default mention parsing behavior for incoming webhooks and the explicit `allowed_mentions` control.
- [OWASP Cross-Site Scripting Prevention Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.html) — output encoding is context-specific; HTML encoding alone does not validate URL schemes or protect JavaScript/CSS contexts.
- [Telegram Bot API](https://core.telegram.org/bots/api) — documents supported formatting and message entities.

**Validation status:** static source review only. No live destination requests or notification tests were performed.

### Scope note — Markdown module versus feed delivery

The standalone `src/markdown.rs` renderer intentionally preserves a subset of raw HTML blocks and recognized inline tags. In this audit pass, no production call site from untrusted feed content into that renderer was established. Therefore this behavior is not promoted to an XSS finding. The feed delivery path reviewed here instead uses `text::html_to_rich` and destination-specific formatters. Keep the two paths separate in future refactors; if the Markdown renderer is later wired to user-controlled feed content or dashboard HTML, require a sanitizer and context-specific URL validation first.


---

## 15. Diagnostics, privacy boundaries and persistent delivery metadata

### DIAG-001 — diagnostics aggregate cardinality is not bounded by the event/file caps

**Severity:** P2 · **Confidence:** source-confirmed unbounded data structures; memory impact depends on the number of distinct feeds, channels, hosts and log messages during one diagnostics day.

Evidence: `src/diagnostics.rs` limits the producer queue to `QUEUE = 50_000` records and each individual latency sample vector to `MAX_SAMPLES = 20_000` (lines 29–34, 95–97, 138–149, 480–487). The daily `Aggregates` object nevertheless retains multiple maps without a maximum number of keys:

- `feeds: BTreeMap<String, FeedAgg>` keyed by URL (lines 548–555, 586–590).
- `pages: BTreeMap<String, String>` keyed by source URL (lines 552–553, 626–628).
- `channels: BTreeMap<String, ChannelAgg>` keyed by channel label (lines 554, 591–593).
- `hosts_ttfb` and `hosts_body` keyed by host (lines 555–556, 679–688).
- `logs: BTreeMap<String, (u64, String)>` keyed by a normalized message prefix, with no total key cap (lines 738–751).
- `panics: Vec<String>` also has no explicit count cap (lines 753–756).

The queue cap only limits records waiting to be processed. It does not cap the number of distinct keys accumulated after records are consumed. Likewise, `MaxFileMB` only stops appending to the event file: `Writer::handle` calls `self.agg.observe(&record)` before checking `self.capped` (lines 368–405), and the summary explicitly continues to aggregate after the file cap is reached. `MAX_SAMPLES` is per individual series, not a global cap on the number of series.

The reviewed configuration loader constructs channel and feed vectors from the supplied configuration without a global channel/feed count ceiling (`src/config.rs::collect_channels`, lines 1256–1304). A large installation or a configuration that changes repeatedly during a day can therefore create many retained aggregation keys. Distinct warning/error message prefixes can also increase `logs` cardinality even when the configured feed set is stable.

**Impact:** optional diagnostics can become a memory-growth path over a long-running day. This is not a remote unauthenticated exploit by itself: it depends on enabling diagnostics and on a large/high-cardinality workload or configuration. The event file's byte cap and the producer queue's item cap do not establish a bound on the daily aggregate's resident memory.

**Recommendation:**
1. Add global per-day limits for distinct feeds, pages, channels, hosts, log groups and anomaly kinds; use an `other/overflow` bucket after the limit.
2. Bound the total number of sample vectors, not only the samples inside each vector.
3. Cap the number and length of panic/log examples; keep counters even when detailed examples are dropped.
4. Consider a total memory/estimated-byte budget for `Aggregates`, with explicit dropped-cardinality counters in the summary.
5. Add synthetic high-cardinality tests (many unique URLs, hosts, channel labels and warning messages) and measure peak RSS while diagnostics remains enabled beyond the event-file cap.

### DIAG-002 — URL redaction does not cover every common credential/session parameter name

**Severity:** P2 · **Confidence:** source-confirmed redaction gap; no real secret exposure was observed.

Evidence: `src/diag.rs::sanitize_url` removes URL userinfo, and redacts query parameter names matching `token|secret|password|auth|key|signature|sig|credential|cookie` (lines 66–110). It has a small explicit harmless-name allow-list (`author`, `authors`, `keyword`, `keywords`). It does not classify common names such as `code`, `session`, `sessionid`, `sid`, `jwt` or `state` as sensitive. A URL containing one of those values can therefore remain unchanged by the sanitizer.

The sanitized URL is then eligible to be stored in diagnostics: `diag::expert` applies `sanitize_value` before calling `diagnostics::record` (`src/diag.rs::expert`, lines 244–256), and the daily aggregation retains and renders feed URLs (`src/diagnostics.rs::Aggregates::feed`, lines 586–590 and 907–936). The event file and generated summary can thus retain a credential-like query value if a configured feed or page URL uses an unrecognized parameter name.

This does **not** establish that the current configuration contains such a secret, or that every `code`/ `state` parameter is sensitive. It establishes that the redaction contract is based on a finite name-pattern heuristic and can miss credentials/session values using other names.

**Recommendation:**
1. Prefer a conservative logging policy: strip query values by default, or preserve only an explicit allow-list of known non-sensitive parameters needed for diagnostics.
2. Add configurable sensitive parameter names and include common session/authentication names such as `code`, `session`, `sessionid`, `sid`, `jwt` and `state`.
3. Consider redacting fragments as well as query values when URLs can carry application state there.
4. Test redaction end-to-end at the serialized diagnostics event and generated summary, not only by unit-testing `sanitize_url`.
5. Keep the existing userinfo, webhook-path, Telegram bot-token and known query-name redactions.

**External references:**
- [OWASP Logging Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html) — session identifiers, access tokens, passwords, URL userinfo and sensitive query values should be masked, removed, hashed or encrypted; logging systems should not become a resource-depletion path.
- [OWASP Session Management Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html) — do not log raw session IDs; use a salted hash if session correlation is necessary.
- [OWASP OAT-015 — Denial of Service](https://owasp.github.io/www-project-automated-threats-to-web-applications/assets/oats/EN/OAT-015_Denial_of_Service) — apply resource limits to operations and inputs that can multiply server-side work. (General resource-control principle; this finding concerns local diagnostic aggregation, not an HTTP API endpoint.)

### SENT-001 — malformed sent-message history silently becomes an empty store

**Severity:** P2 · **Confidence:** source-confirmed data-loss behavior; no runtime corruption test was performed.

Evidence: `src/sent.rs::init` reads `sent.json` with `read_to_string`, attempts to deserialize `Vec<Kept>`, and uses `unwrap_or_default()` for both I/O and parse failures (lines 137–151). There is no distinction between a missing file, a permission/I/O error, and malformed or truncated JSON, and no quarantine/backup of the original bytes. `sent.json` is subsequently rewritten atomically after new messages are recorded (`save` / `to_json`).

The file is not the primary duplicate-delivery history: that is maintained separately in `cache.json` and the in-flight journal. However, `sent.json` holds the recent Discord message IDs and slim entry data used by rerendering and Steam post merging (module documentation and `Record`/ `Kept` definitions at the start of `src/sent.rs`). A malformed file can therefore silently remove the application's ability to rebuild/edit those prior posts or merge later information into them. A subsequent successful save can replace the damaged original with the now-empty/partially rebuilt store, making recovery harder.

**Recommendation:**
1. Treat `NotFound` as an empty first-run store, but surface other read errors distinctly.
2. On malformed JSON, preserve the original bytes in a collision-safe quarantine file and report that rerender/merge history is unavailable.
3. Do not overwrite the original until an explicit recovery/reset decision or a verified replacement is made.
4. Add tests for missing, truncated, malformed, permission-denied and oversized `sent.json`, including a restart followed by a new record/save.
5. Document that loss of this auxiliary file does not erase the primary delivery deduplication history, to avoid conflating the impact with duplicate-post risk.

**Validation status:** static source review only. No diagnostics run, no URL redaction test executed, no synthetic high-cardinality workload created, no state file modified, and no test/build/CLI/CI command run.


---

## 16. Crash-loop recovery and dashboard request admission

### STOP-001 — malformed crash-stop state disables crash-loop suppression (availability trade-off)

**Severity:** P2 · **Confidence:** source-confirmed fail-open behavior; runtime crash-loop impact not reproduced.

Evidence: `src/stopper.rs::read` reads the whole `cache.stopped.json`, attempts to deserialize `BTreeMap<String, Stop>`, and maps every read or parse failure to an empty map (`src/stopper.rs`, lines 74–78). The same helper is used by `left_alone`, `note`, `known` and `forget`. If the file is malformed, a later panic can therefore start from an empty map and atomically replace the old file, losing prior suppression records.

**Important qualification:** this is not evidence of accidental primary delivery-history loss, and it is not automatically a process-restart vulnerability. The unit test `a_feed_is_left_alone_for_longer_each_time` explicitly writes malformed JSON and asserts that `left_alone` returns empty and that a subsequent `note` starts the count again at one (test near the end of `src/stopper.rs`). That documents an intentional availability-first policy: a damaged auxiliary stop file does not prevent feeds from running. The trade-off is that previous crash suppression can be lost, so a repeatedly panicking feed may be retried.

**Recommendation:**
1. Document the fail-open policy explicitly in the user-facing diagnostics and recovery guide.
2. Consider quarantining malformed bytes before resetting the suppression map, using `state::put_aside`, so evidence of the previous crash history is retained.
3. Distinguish `NotFound` from permission/I/O errors even if the chosen policy remains fail-open.
4. Add a test that verifies the warning and quarantine behavior, without making this auxiliary file a hard dependency for normal delivery.
5. Keep a maximum file size and maximum number/length of feed keys as defense-in-depth.

**Validation status:** static source review. The source test's intended fail-open behavior was inspected; no crash loop was induced and no tests were run in this audit.

### REQUEST-001 — dashboard request spool has no total admission or storage bound

**Severity:** P2 · **Confidence:** source-confirmed unbounded queue and per-scan work; practical exposure depends on dashboard access and workload.

Evidence: src/requests.rs sets MAX_FILE = 64 * 1024 and MAX_PER_TICK = 100 (lines 38–39). The file-size limit applies to each request file, while MAX_PER_TICK is only a processing batch limit. submit creates a uniquely named JSON file for every request and has no check for total file count, total bytes, per-session rate, duplicate requests or queue capacity (lines 48–61).

More importantly, pending first reads every directory entry into a Vec<PathBuf>, filters and sorts the complete list, and only then takes the first 100 entries (lines 65–77). Thus the batch limit does not bound directory enumeration, path allocation or sorting cost. Each processed request is removed separately by done; a Forget request for an active channel is explicitly left in the queue by app::apply_requests (lines 3910–3920), so backlog can persist while that channel remains busy. The dashboard's channel-history page also calls requests::pending to display waiting Forget actions (src/dashboard/ui.rs, lines 2737–2747), causing another full queue scan on page rendering.

The queue is used by dashboard actions such as Check, Forget, Enable and Added (src/dashboard/ui.rs, lines 2855–2881; src/dashboard/simple.rs, lines 1055–1060 and 2484–2490). Where dashboard password authentication is enabled, this is an authenticated control-plane resource issue, not evidence of an unauthenticated public endpoint. A local/passwordless dashboard deployment also needs its network binding and access controls considered.

**Impact:** a large backlog can consume unbounded disk space and make each worker tick (and relevant dashboard history-page render) perform O(N) directory collection plus O(N log N) sorting before processing at most 100 requests. The per-file 64 KiB limit does not cap total spool storage. Repeated requests can also be redundant work rather than distinct user intent.

**Recommendation:**
1. Enforce a global and per-client/session maximum for queued request count and total bytes before writing a file; return an explicit capacity error.
2. Coalesce idempotent requests (for example, one pending Check per channel and one equivalent Enable per feed) while preserving ordering where ordering is semantically important.
3. Bound the number of directory entries inspected per scheduler tick without first materializing and sorting the entire directory; use a bounded queue/index or incremental cursor.
4. Define expiry and dead-letter behavior for requests that remain blocked, especially Forget requests waiting on a busy channel; do not silently discard a valid action without reporting it.
5. Expose queue depth, oldest age, bytes, rejected/coalesced count and stale/dead-letter count in diagnostics/health.
6. Add tests for queue saturation, many duplicate requests, a long-lived busy-channel backlog, malformed files, and a very large directory. Measure both worker-tick and dashboard-page cost.

**External references:**
- [OWASP API4:2023 — Unrestricted Resource Consumption](https://api-security.owasp.org/editions/2023/en/0xa4-unrestricted-resource-consumption/) — recommends limits on input sizes, interaction frequency and resource use.
- [OWASP WSTG-APIT-06 — Rate Limiting and Resource Consumption](https://wstg.owasp.org/latest/16-API_Testing/06-Rate_Limiting_and_Resource_Consumption/) — covers missing request, upload-count and query/resource limits; testing should be done in an agreed staging environment.
- [NIST SP 800-228 — Guidelines for API Protection for Cloud-Native Systems](https://csrc.nist.gov/pubs/sp/800/228/final) — describes quotas, timeouts and concurrency limits as controls against unrestricted compute/storage consumption.

### Scope note — blocking state saves

The audit found save_blocking methods alongside async serialized save paths in state.rs and feed_store.rs. The production call sites found in StateStore::migrate_legacy_snapshots run during StateStore::open_with startup migration, before the application scheduler begins concurrent feed/delivery work. They are not promoted to a writer-race finding on the current evidence. Keep this lifecycle assumption explicit if migration is later callable at runtime.

**Validation status:** static source review only. No dashboard requests were submitted, no queue or state file was created/modified, no crash loop was induced, and no test/build/CLI/CI command was run.


## 17. Scheduler task failure and cancellation semantics

### SCHED-001 — panicked channel task is not removed from the scheduler's active set

**Severity:** P2 · **Confidence:** source-confirmed control-flow defect; runtime impact inferred from Tokio task semantics, not reproduced.

Evidence:
- The long-running scheduler stores channel runs in `JoinSet<(String, String, u64, Result<ChannelResult, Stop>)>` (`src/app.rs::run_queue`, around lines 3646 onward).
- Each selected channel is added to the local `active: Vec<String>` before its task is spawned.
- The task calls `worker.check(&channel, until).await`; this path invokes `crate::stopper::on(url, pipeline.fetch(...))` and `stopper::on(url, take)` around feed work (around lines 2971 and 3166). A panic in that task is therefore surfaced to the parent as a Tokio `JoinError`.
- `handle_done` begins with `let Ok((key, label, minutes, result)) = done else { return; }; `. On a `JoinError`, it returns before `active.retain(|k| k != &key)`. The panicked channel remains marked active indefinitely.
- The scheduler's capacity check and channel picker both use `active`. Consequently, each such panic permanently consumes one concurrency slot and prevents that channel from being selected again. With `MaxConcurrentChannels = 1`, one panic can stall all subsequent channel checks; with a larger limit, repeated panics can exhaust all slots.
- The one-shot `run_once` path also treats `Some(Err(_))` from `running.join_next()` as an empty branch and does not count the channel as checked or return a failure. Its comment says a panic ends the program, but a panic in a Tokio spawned task is reported through the join result; it does not automatically unwind the parent task.

This matters in conjunction with `stopper.rs`: the panic hook can record which feed panicked, but the scheduler itself continues running with stale active bookkeeping. The code's crash-stop feature description assumes process restart behavior for panics, whereas a panic isolated inside a spawned Tokio task does not by itself terminate the process.

**Impact:** a feed-triggered panic can silently reduce scheduler capacity permanently. Under sequential configuration, it can stop all future scheduled work while the process remains alive. The one-shot path can also return an apparently ordinary result despite a panicked channel task.

**Recommendation:**
1. Preserve the channel identity outside the task result (for example, in a task-ID-to-channel map) so the scheduler can always remove the active key when a join returns `Err(JoinError)`.
2. Handle panic and cancellation separately: log the channel/feed, update its schedule with bounded backoff, and expose a failed run rather than silently ignoring it.
3. Decide whether a panic should terminate the whole process or be isolated. If isolation is intended, make the scheduler's bookkeeping and crash-stop policy explicitly support it.
4. In `run_once`, count and report panicked channel tasks as failures; do not silently treat them as normal completion.
5. Add deterministic tests around a deliberately panicking channel task, verifying that the active slot is released, other channels continue, and the one-shot result reports failure.

**External references:**
- [Tokio JoinSet documentation](https://docs.rs/tokio/latest/tokio/task/struct.JoinSet.html) — spawned tasks are collected and joined; task completion is reported as `Result<T, JoinError>`.
- [Tokio task documentation](https://docs.rs/tokio/latest/tokio/task/) — panics in spawned tasks are reported through task join results rather than automatically panicking the parent task.
- [Tokio select! cancellation-safety documentation](https://docs.rs/tokio/latest/tokio/macro.select.html) — cancellation behavior depends on the awaited operation; scheduler shutdown and task cancellation need explicit semantics.

**Validation status:** static source review only. No task was deliberately panicked, no scheduler was launched, and no tests/build/CLI/CI command was run.


## 18. Delivery-history dirty-state recovery

### STATE-002 — dirty-flag ordering is not independently actionable after the state store latches unsafe (withdrawn)

**Status:** Withdrawn as a standalone finding after tracing the failure path through `src/state.rs`.

The earlier review correctly observed that `App::persist` clears `unsaved` before `save_histories` completes, and that the end-of-channel flush swaps the flag to false before attempting its save. However, the downstream consequence was overstated.

The actual persistence path is:
- `StateStore::save` calls `self.block(...)` on either a filesystem write failure or a failed `spawn_blocking` join.
- `block` latches the delivery store as unsafe.
- Subsequent `StateStore::with` and `StateStore::save` calls call `check()` and reject further mutations/writes.
- `App::persist` propagates the save error, so the channel run exits through its error path. The shutdown flush also fails closed against the latched unsafe state.

Therefore, the false `unsaved` value does not by itself permit later channel work to continue and overwrite the old cache or silently treat the store as healthy. The in-memory changes can be lost when the process exits, but the store's unsafe latch is the primary guard and prevents the proposed follow-up write/retry path from being used.

**Conclusion:** the ordering is worth simplifying for maintainability, but this audit does not count it as a confirmed data-loss defect or P2 finding. Do not implement a dirty-flag-only fix without designing how it interacts with the fail-closed state latch.

**Validation status:** static source review. No write failure was induced and no tests/build/CLI/CI command was run.


## 19. HTTP cancellation between journal commit and request start

### DELIVERY-004 — cancellation can be reported as an ambiguous POST before the request future is polled

**Severity:** P2 · **Confidence:** source-confirmed control flow; exact race window follows Tokio `select!` polling semantics. Not runtime reproduced.

**Affected path:** `src/http.rs::send_json` → `post_inner` → `src/in_flight.rs::Note::out` → `src/app.rs::deliver/process`.

Evidence:
1. `send_json` attaches the current in-flight `Note` to POST requests.
2. `post_inner` builds the request, checks `cancel.is_cancelled() || net.shutdown.is_cancelled()`, then awaits `note.out()`. `Note::out` durably writes the post to the in-flight journal via `Journal::begin` and `write_atomic`.
3. After that await, there is no second cancellation check and no explicit marker that `request.send()` has actually been polled/started.
4. The code immediately enters:
   ```rust
   let response = tokio::select! {
       sent = request.send() => ...,
       () = cancel.cancelled() => return unanswered("stopped"),
       () = net.shutdown.cancelled() => return unanswered("stopped"),
   };
   ```
5. Tokio documents that `select!` randomly chooses which branch to poll first by default and returns when the first branch completes. If cancellation has already occurred while the journal write was in progress, the cancellation branch can win before the `request.send()` future is polled. In that execution, the HTTP request has not been initiated, but the code returns `HttpError::Unanswered` rather than `HttpError::Cancelled`.
6. `send_json` deliberately does not call `note.back()` for `Unanswered`, preserving the journal as though the POST may have reached the server.
7. `App::deliver` maps `SendError::Unconfirmed` to `Sent::Unconfirmed` when `Settings.RetryUnconfirmed` is not explicitly true. The default helper returns true only for the explicit JSON boolean `true`; otherwise it chooses the keep-as-sent policy.
8. The per-entry path then counts `Sent::Unconfirmed` as an output, persists its identity to delivery history, and calls `note.recorded()`. The digest path similarly treats an unconfirmed result as kept when retry is disabled, persists the digest entries and records the note.

**Impact:** a shutdown/cancellation that lands during the durable journal write can win the `select!` before the HTTP request future is first polled. The application can then classify a request that never started as an ambiguous delivery and, under the default keep-as-sent policy, permanently record the entry as sent. This is a narrow timing window, but it is a genuine message-loss path rather than the deliberate at-most-once trade-off for a request that may already have reached the provider.

This affects both explicit cancellation and `net.shutdown`. It is especially relevant during graceful shutdown because the journal write includes filesystem durability work before the request begins.

**Recommendation:**
1. After `note.out().await`, re-check both cancellation tokens before constructing the network race. If already cancelled, return `HttpError::Cancelled`; `send_json` will then call `note.back()`.
2. Make the boundary explicit: distinguish “journal committed, request not started” from “request future has been polled and may have reached the provider”. Do not classify the former as `Unanswered`.
3. Ensure the request-start transition and cancellation selection have deterministic ordering. A `biased;` select with the request branch first can ensure the request future is polled before an already-ready cancellation branch, but this must be reviewed carefully because it changes shutdown fairness; an explicit start state is clearer.
4. Keep cancellation before request start as a definite no-send result. Keep cancellation after request start as ambiguous unless transport/provider evidence proves otherwise.
5. Add deterministic tests with a controllable journal-write barrier: cancel while `Note::out` is pending, release the barrier, verify the request transport was never invoked, verify the journal note is backed out, and verify no delivery history is committed. Add a second test cancelling after request start and verify it remains unconfirmed.
6. Cover both `cancel` and `net.shutdown`, both individual and digest sends, and both values of `RetryUnconfirmed`.

**External references:**
- [Tokio `select!` documentation](https://docs.rs/tokio/latest/tokio/macro.select.html) — default branch polling order is randomized; `select!` returns on the first completed branch and cancels the others.
- [Reqwest `RequestBuilder::send`](https://docs.rs/reqwest/latest/reqwest/struct.RequestBuilder.html) — `send` constructs and sends the request through the returned future; the distinction between constructing the future and polling it matters here.
- [HTTP Idempotency-Key overview](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Idempotency-Key) — POST is not inherently idempotent, explaining why ambiguous post-send cancellation must remain distinct from a definite pre-send cancellation.

**Validation status:** static source review only. No cancellation was injected, no HTTP request was made, and no tests/build/CLI/CI command was run.


### DELIVERY-005 — post-rename directory-sync error can leave a phantom in-flight record

**Severity:** P2 · **Confidence:** source-confirmed error ordering; crash/restart consequence inferred from the recovery path. Not runtime reproduced.

Evidence:
- `state::write_atomic` delegates to `replace(..., lasting=true, ...)`.
- `replace` writes and syncs the temporary file, renames it over the destination, and only then calls `sync_dir(dir)`. A directory-sync error is returned even though the rename has already happened and the new destination path is visible.
- `Journal::write` propagates that error from `write_atomic`.
- `Journal::begin` treats every write error identically: it removes the newly inserted post from the in-memory `posts` map and returns an error.
- Consequently, if the error occurs after rename (for example, the file sync and rename succeed but directory fsync fails), the journal file may already contain the new post while the in-memory journal has rolled it back.
- `Note::out` then returns an error, so `post_inner` does not proceed to `request.send()`. Its caller invokes `note.back()`, but the Note has no assigned number because `begin` returned an error; `back()` therefore cannot remove the already-renamed file record.
- If the process terminates uncleanly before a later successful journal rewrite or clean journal removal, the next startup reads this record through `Journal::left()`. With the default keep-as-sent policy (`RetryUnconfirmed` is true only when explicitly set to JSON `true`), `settle_left_posts` can add its entry identity to delivery history even though no provider request was attempted.

**Impact:** a rare filesystem durability error after the atomic rename can create a false in-flight record for a request that was definitely not sent. If the process then crashes before cleaning/replacing the journal, startup recovery may suppress the entry as already sent. This is distinct from DELIVERY-004: DELIVERY-004 is cancellation after the journal write, while this finding is the journal writer itself returning an error after publishing the new file.

**Recommendation:**
1. Make `Journal::begin` reconcile the on-disk state after an error that can occur after rename. Do not assume every `write_atomic` error means the old destination is still present.
2. Consider changing the state-write API to report whether rename occurred separately from whether the directory sync completed, or use a transaction outcome type that distinguishes pre-commit failure from post-rename durability uncertainty.
3. On post-rename error, retain the in-flight record as an ambiguous journal commit and prevent the HTTP request from proceeding; do not silently roll back only the in-memory map.
4. Before retrying or clearing, rewrite the journal from the authoritative in-memory map and verify success; preserve fail-closed behavior if the filesystem cannot establish a consistent journal.
5. Add fault-injection tests for failures at temp creation, write, file sync, rename, and directory sync. Specifically verify the case where rename succeeds but directory sync fails, followed by abrupt termination and startup recovery.

**Validation status:** static source review only. No filesystem fault was injected, no journal/cache file was created, and no tests/build/CLI/CI command was run.


### DELIVERY-006 — ambiguous Steam-merge edit falls back to a new Discord POST

**Severity:** P2 · **Confidence:** source-confirmed fallback control flow; duplicate outcome depends on the remote PATCH having applied before its response was lost. Not runtime reproduced.

**Affected path:** `src/app.rs::merge_steam` / `maybe_merge` → `src/deliver.rs::edit_webhook` → `webhook_call`.

Evidence:
- When `Settings.SteamMerge` is enabled and an earlier Steam/SteamDB post is found, `merge_steam` calls `deliver::edit_webhook` to update that existing Discord message.
- `edit_webhook` uses `webhook_call(..., edit=true, ...)`.
- `webhook_call` retries an `HttpError::Unanswered` edit once, on the reasoning that editing the same message twice is safe.
- If the retry is also unanswered, the final conversion maps `SendError::Unconfirmed` to `SendError::Failed` for edits.
- `merge_steam` handles every non-cancellation edit error identically: it logs “could not merge ... posting it separately” and returns `Ok(None)`.
- `App::deliver` interprets `None` as “continue with a normal new message”, and sends a new Discord POST.
- The HTTP in-flight journal is attached only to POST requests (`send_json` sets `note` only when `method == POST`). The PATCH edit itself is not separately journaled or recorded as an uncertain edit outcome.

**Impact:** if Discord applies the first PATCH but the response is lost, and the retry also produces an unanswered result, XFeeder can post a new message for the same Steam update even though the earlier message may already contain the merged update. This creates duplicate visible content and can create a second notification. The risk is limited to the optional Steam merge path and ambiguous edit failures; ordinary successful edits and definitive errors are not affected in the same way.

**Recommendation:**
1. Do not treat an ambiguous PATCH outcome as a definitive merge failure. Preserve a distinct “edit unconfirmed” result.
2. On an unconfirmed edit, avoid automatically issuing a new POST in the same run. Defer reconciliation to a later check or inspect the existing message if the provider offers a reliable read path.
3. Keep definitive failures (e.g. confirmed 404 for deleted message) separate from ambiguous network/timeout outcomes; only the former should immediately fall back to a new message.
4. Update `sent.json` only after a confirmed edit, but also persist a bounded pending-merge record if recovery needs to distinguish an uncertain edit from an unattempted one.
5. Add fault-injection tests for: PATCH applied + response lost; PATCH not applied + response lost; retry succeeds; retry also unanswered; definitive 404; cancellation. Assert that an ambiguous edit never automatically causes a second POST.

**Validation status:** static source review only. No Discord request was made, no Steam merge was triggered, and no tests/build/CLI/CI command was run.


## 20. Steam PICS persistent-state recovery

### STEAMPICS-001 — unreadable or malformed Steam PICS state is treated as a fresh install

**Severity:** P2 · **Confidence:** source-confirmed fallback and overwrite path; missed-event outcome follows from the baseline/diff algorithm. Not runtime reproduced.

**Affected state:** `steam_pics.json`, which stores the per-AppID change number, flattened Steam app metadata, branch/build state and retained events, as well as the free-package change cursor and entries.

Evidence:
- `Runner::load` reads the file with `std::fs::read(path).ok()`, parses it with `serde_json::from_slice(...).ok()`, and applies `unwrap_or_default()` to the entire chain. This treats NotFound, permission/I/O errors, truncated JSON and malformed JSON identically.
- On that fallback, `self.apps` and `self.free` become empty maps, `free_since` becomes zero, and no damaged-file quarantine or operator-visible unsafe state is produced.
- The writer emits a `version: 1` field, but `Runner::load` does not validate the version or require the expected root/object shape. A syntactically valid but structurally incompatible JSON document (for example, an object without an `apps` object) also becomes empty maps through the `data.get(...).as_object` fallbacks.
- The method still records `self.path = Some(path)`, so the same Runner does not retry loading the file on later calls for that path.
- `Runner::apply` then sees known AppIDs without an old `flat` snapshot. It creates a `current_build` baseline rather than diffing against the previous saved build. This is intentional for a genuinely new installation, but is incorrect when a previously populated state file was merely unreadable or corrupt.
- The normal fetch path calls `runner.take(...)` and, when persistence is enabled, `runner.save_or_warn()`. The save serializes the now-reset state and writes it through `state::write_atomic`, potentially replacing the original malformed file with the new baseline.
- The live path also calls `runner.load` before applying new Steam data and may save the reset state after processing.

**Impact:** if a previously populated `steam_pics.json` is malformed or temporarily unreadable, XFeeder can silently forget the last known Steam change numbers and branch metadata. The next successful Steam response is treated as a first observation, not a change from the previous snapshot. Builds or branch changes that occurred since the last good save can therefore be omitted from the generated Steam PICS feed. If the subsequent save succeeds, the previous state file is overwritten, removing the opportunity for manual recovery. The free-package cursor can also reset and change the range of Steam package history queried.

This is separate from the main delivery cache and in-flight journal: those stores protect already-generated entry identities and uncertain outbound posts, but cannot recreate Steam PICS events that were never generated because the old Steam state was discarded.

**Recommendation:**
1. Distinguish `NotFound` (valid first-run state) from all other read errors.
2. On permission/I/O errors, refuse to replace the existing state and surface a persistent warning or disabled Steam PICS state until the operator can recover it.
3. On malformed JSON, preserve the original using the same quarantine/restore discipline used by the delivery cache; do not silently substitute an empty object.
4. Only mark a path loaded after its state has been read and validated, or explicitly retain a failed-load state so the same process cannot proceed as if it were a new install.
5. Add fault-injection tests for missing, unreadable, truncated and malformed files, including a subsequent successful Steam response and attempted save. Assert that the original file is preserved and that the previous change cursor is not silently discarded.

**Validation status:** static source review only. No Steam connection, state-file mutation, corruption injection or test/build/CLI/CI command was performed.

### STEAMPICS-002 — failed Steam PICS state save clears the dirty flag before durability is confirmed

**Severity:** P2 · **Confidence:** source-confirmed flag ordering and shutdown path; lost-intermediate-event impact is inferred from restart recovery. Not runtime reproduced.

Evidence:
- `Runner::save` sets `last_saved = Some(Instant::now())` and `unsaved = false` before it serializes the state and calls `state::write_atomic`.
- If serialization or the atomic filesystem write fails, `save` returns the error, but it does not restore `unsaved = true`.
- `save_or_warn` only logs the error; it does not re-mark the Runner dirty.
- `save_sometimes` chooses `SAVE_EVERY` only while `unsaved` is true. After the failed save, it instead uses the normal `MinIntervalMinutes` interval, while `last_saved` has just been advanced despite the failed write.
- The shutdown `flush` writes only when `runner.unsaved && watch().is_some_and(|watch| watch.persist)`. Because the failed save already cleared the flag, a graceful shutdown can skip the final retry entirely.
- The normal Steam PICS fetch path attempts to save after `runner.take`; live mode saves through `save_sometimes`. Both paths share the same premature dirty-flag clear.

**Impact:** a failed write can leave newer Steam PICS state only in memory while the on-disk file remains older. A later successful periodic save may recover it, but a shutdown before that retry can discard the in-memory state. On restart, XFeeder compares current Steam data with the older persisted snapshot; it may recover the net latest change, but intermediate build/branch transitions that were observed only in the lost in-memory state may no longer be reconstructible. This is a persistence-retry defect, not evidence that the main delivery cache has the same behavior.

**Recommendation:**
1. Keep `unsaved` true until the complete atomic write returns success.
2. Update `last_saved` only after a successful write; on failure, preserve the previous successful timestamp.
3. Make shutdown flush attempt a write whenever state is dirty, independent of the normal periodic interval.
4. Add a deterministic write-failure test: mutate Runner state, force the first save to fail, assert it remains dirty, then call flush with a working destination and verify the state is persisted.
5. Add a restart-oriented test with multiple Steam change transitions between the last successful save and the failed-save shutdown, verifying that the recovery behavior is explicit and does not silently lose transitions.

**Validation status:** static source review only. No filesystem write failure was induced, no Steam state was modified, and no tests/build/CLI/CI command was run.


## 21. Dashboard request queue fairness and head-of-line blocking

### REQUEST-002 — 100 permanently pending requests can starve every newer dashboard action

**Severity:** P2 · **Confidence:** source-confirmed queue selection and retention behavior; indefinite starvation follows from the same deterministic selection on each scheduler pass. Not runtime reproduced.

**Affected path:** `src/requests.rs::pending` and `src/app.rs::apply_requests`.

Evidence:
- `pending` reads every directory entry, sorts all `.json` paths lexicographically, then returns only the first `MAX_PER_TICK = 100`.
- `apply_requests` iterates those returned requests in filename order.
- A `Forget` request is deliberately retained when its channel is currently active: the `busy` branch executes `continue` without calling `requests::done`.
- A `Forget` request is also retained when `app.forget_entry(...).await` returns an error. The error is logged, but the request file is not removed, moved to a dead-letter area, delayed, or otherwise marked as attempted.
- On the next scheduler pass, `pending` again sorts the same directory and chooses the same oldest 100 files. If those 100 requests remain busy or fail, they remain the selected batch and later files are never returned.
- The scheduler invokes `apply_requests` in its normal queue loop. Thus the same head-of-line set can be retried repeatedly while newer `Check`, `Enable`, `Added`, or `Forget` actions wait behind it.
- This composes with SCHED-001: a panicked channel task can remain in `active` indefinitely, which can keep its `Forget` requests permanently busy. It also composes with a latched unsafe delivery state, where repeated `forget_entry` errors can leave requests on disk.

**Impact:** a backlog of 100 oldest requests that cannot complete can starve every later dashboard request, even if those later requests are immediately actionable. The worker may continue to run normally while the dashboard reports newer actions as queued; those actions are not necessarily reached. The queue's existing lack of total admission/storage bounds (REQUEST-001) makes it possible for the backlog to grow, while this finding explains a separate correctness/fairness failure: not just expensive scanning, but starvation.

This is not a claim that one busy request blocks the whole queue. The starvation threshold follows from the fixed 100-entry selection: the first 100 must remain pending. A single stuck request occupies only one place in the batch; 100 retained requests are sufficient to prevent later filenames from entering the batch.

**Recommendation:**
1. Do not select work solely by the first 100 filenames if requests can remain pending indefinitely.
2. Add bounded retry metadata and exponential/backoff scheduling, or move repeatedly failing requests to a visible dead-letter queue with an operator retry action.
3. For busy `Forget` requests, avoid letting one channel monopolize the front of the queue: defer them to a later eligibility time or use a fair per-channel queue.
4. Add a scan cursor or bounded priority structure so one blocked request set cannot permanently exclude later work.
5. Keep idempotency, but coalesce equivalent `Check` and `Enable` requests and safely deduplicate equivalent `Forget` requests.
6. Expose pending count, eligible count, oldest age, retry count, and dead-letter count separately; a single queue-depth number does not reveal head-of-line starvation.
7. Add deterministic tests with 100 oldest requests retained as busy, then append a valid `Check` and `Enable`; verify the newer actions are serviced without deleting the valid blocked requests. Add a second case where 100 `Forget` operations fail due to unsafe state and verify that the queue remains fair after recovery.

**Design reference:** Tokio's bounded `mpsc` channel provides a fixed capacity and backpressure when full. It is a useful admission-control building block, but it does not by itself solve persistence or fair retry scheduling; the on-disk spool still needs explicit retry/expiry/dead-letter semantics. See [Tokio bounded mpsc channel](https://docs.rs/tokio/latest/tokio/sync/mpsc/fn.channel.html).

**Validation status:** static source review only. No dashboard requests were submitted, no queue was populated, no channel was forced to panic or remain active, and no test/build/CLI/CI command was run.


### STEAMPICS-003 — historical AppID snapshots have no retention or cardinality limit

**Severity:** P2 · **Confidence:** source-confirmed absence of pruning in the reviewed Runner lifecycle; long-term disk/RAM impact depends on how many distinct Steam AppIDs are configured over time.

Evidence:
- `Runner::load` restores the complete `apps` object from `steam_pics.json`.
- `Runner::apply` uses `self.apps.entry(appid)` to insert/update only AppIDs present in the current Steam response. The reviewed implementation contains no `retain`, `remove`, maximum-AppID count, last-used timestamp, or age-based cleanup for this map.
- `Runner::save` serializes the complete `self.apps` map into `steam_pics.json`.
- Each retained AppID stores its latest flattened app metadata and up to `EVENTS_KEPT = 50` generated events. The per-AppID event cap limits one dimension, but it does not cap the number of AppIDs or the size of each flattened metadata map.
- `Watch::collect` builds the current AppID set from every `steampics://` string in the config. Removing an AppID from configuration does not remove its prior entry from `Runner::apps`.

**Impact:** a long-running instance that follows many different Steam AppIDs over time can accumulate historical AppID records even after those feeds have been removed from configuration. The complete accumulated object is restored into memory on load and serialized on saves. This can increase state-file size, startup parsing/clone cost, memory use, and every subsequent state rewrite. The current 50-event cap is not a total store bound.

**Qualification:** retaining old AppIDs may be intentional to preserve history if a feed is later re-added. The source does not establish that the retention is accidental. The issue is the lack of a documented or bounded retention policy, not proof that every old record is useless.

**Recommendation:**
1. Define the intended re-add behavior and the minimum historical window required for it.
2. Add a configurable or fixed retention policy for AppIDs absent from the current configuration, with a conservative grace period and clear documentation.
3. Before pruning, verify that the primary delivery history remains the authority for duplicate suppression and that removing a PICS snapshot cannot cause an old event to be reposted.
4. Add a total byte/AppID budget and expose current AppID count and state-file size.
5. Add a deterministic test that adds many distinct AppIDs, removes them from the watch set, advances the retention clock, and verifies that pruning preserves active/recent entries and the intended re-add semantics.

**Validation status:** static source review only. No Steam AppIDs were queried, no state file was generated, and no tests/build/CLI/CI command was run.

### STEAMPICS-004 — RawLog's 20 MiB rotation threshold is not a hard per-write or file-size limit

**Severity:** P2 · **Confidence:** source-confirmed rotation and buffering behavior; exact overshoot depends on the size of a Steam change batch. Not runtime reproduced.

Evidence:
- `Settings.SteamPics.RawLog` defaults to enabled unless explicitly set to `false`.
- `RAW_LOG_MAX_BYTES` is 20 MiB, but `append_raw_log` checks the existing file size before appending and rotates only when the old file is already greater than the threshold.
- It does not calculate the prospective size (`existing_len + encoded_batch_len`) or split a batch to fit the remaining space.
- The function serializes every supplied log record into one in-memory `Vec<u8>`, then writes the complete vector in one `write_all` call. There is no byte cap on that buffer or on one append.
- `RAW_CHANGES_MAX = 5000` caps the number of raw key changes recorded per AppID, not the byte size of each key/value or the aggregate size across AppIDs.
- Steam PICS queries AppIDs in chunks of 100 at the network layer, but `steam_pics::ask`/ `steam_net::info` aggregate results across all chunks before `Runner::apply` creates the full `log` vector. The 64 MiB Steam message cap therefore does not imply a 20 MiB cap on the whole change log batch.

**Impact:** a single large change batch can make `steam_pics.changes.jsonl` exceed 20 MiB by an arbitrary batch-dependent amount. Because the complete serialized batch is also held in `out`, a large batch temporarily consumes additional memory. On the next append, the oversized file is rotated to `.1`, but that does not prevent the current append from exceeding the threshold or bound the combined size of the active and rotated logs. This affects the optional diagnostic/raw change log, not the primary `steam_pics.json` state or delivery history.

**Recommendation:**
1. Treat 20 MiB as a strict budget: serialize records incrementally and rotate before writing a record/batch that would exceed the active-file limit.
2. Define behavior for a single record larger than the limit (truncate selected values, omit large fields with a marker, or reject it with a warning).
3. Bound encoded key/value bytes as well as the number of changes.
4. Avoid building the complete serialized batch in a second unbounded `Vec`; stream through a bounded writer.
5. Bound total retained bytes across the active file and `.1` backup, and make rotation robust if the previous backup already exists.
6. Add tests for an append just below the limit, an append that crosses it, a single oversized record, multiple AppIDs in one batch, and repeated rotation. Assert the total on-disk budget and memory behavior.

**Validation status:** static source review only. RawLog was not enabled or exercised, no log file was created, and no tests/build/CLI/CI command was run.



## 22. Claude Code implementation handoff and audit contract

This document is the implementation handoff for a separate coding agent (Claude Code). The audit author is responsible for static research, evidence collection, prioritization and documentation only. No Rust implementation changes are authorized by this audit workflow.

### Required implementation workflow

1. **Use the Beta branch as the source of truth.** Re-read the current branch before implementing each finding. Line numbers and control flow can change after earlier fixes; do not blindly apply this report to a newer tree.
2. **Implement one coherent finding or tightly related group at a time.** Keep changes small enough to review and bisect. Avoid broad refactors mixed with correctness/security fixes.
3. **Preserve existing behavior unless a finding explicitly calls for a behavior change.** In particular, preserve delivery idempotency, cancellation semantics, mention suppression, provider-specific rate-limit handling, atomic persistence and existing CI supply-chain controls.
4. **Add regression tests before or alongside each fix.** Use the scenarios in each finding and Section 8. Include fault injection for filesystem and ambiguous network outcomes where practical. Tests proposed in this report have not been run.
5. **Do not convert uncertainty into a security claim.** Several items are resource-boundary gaps, race possibilities or inferred failure outcomes, not demonstrated exploits. Keep confidence and impact language proportional to evidence.
6. **Re-check cross-component invariants.** Changes to the delivery journal, sent history, Steam PICS snapshots, request spool, scheduler active set and config persistence can affect one another. Review startup recovery, graceful shutdown, cancellation and repeated execution, not only the immediate function.
7. **Document every intentional trade-off.** Examples include preserving historical AppIDs, whether ambiguous provider operations are retried, and how corrupt state is quarantined or recovered.
8. **Run validation only in the implementation workflow.** This static audit did not execute builds, tests, CLI commands, Docker, systemd, CI or live provider/API requests. Claude Code should report exactly which checks it runs and their outcomes; do not describe proposed tests as passing.
9. **Keep the audit synchronized.** After a fix is merged or otherwise verified, update the corresponding finding with the commit/reference, changed behavior, tests actually run and any residual limitation. Do not mark an item fixed solely because code was edited.

### Suggested implementation order

| Order | Findings / area | Rationale |
|---|---|---|
| 1 | P1 delivery journal corruption; ambiguous journal commit (DELIVERY-005); DNS validation boundary; IPv6 public-address policy; Discord shared 429; Scrapling output cap | Highest potential for lost/duplicate delivery, SSRF policy bypass, incorrect address classification, rate-limit violations or memory exhaustion. |
| 2 | Steam PICS load/save recovery (STEAMPICS-001/002); request starvation (REQUEST-002); scheduler panic lifecycle (SCHED-001); ambiguous Steam merge edit (DELIVERY-006); sent history corruption (SENT-001) | Persistent-state correctness, queue liveness and duplicate/omitted notifications. |
| 3 | Request spool admission (REQUEST-001); diagnostics aggregate cardinality and URL redaction; parser/JSON-LD/XML/OPML budgets; protobuf field amplification; Steam RawLog and AppID retention | Resource ceilings, privacy hygiene and long-running stability. |
| 4 | Dashboard config transaction/environment/verification/auth behavior; SteamCMD temp credentials/output; deployment hardening; Docker reproducibility; release-tag validation; documentation alignment | Defense in depth, operator experience and supply-chain/release consistency. |

This order is a triage suggestion, not a claim that every P2 has equal impact or that the implementation sequence is dependency-free. Re-evaluate dependencies and current code before each change.

### Audit status and interpretation

- Findings in this report are based on static source inspection unless a section explicitly cites an external contract or states otherwise.
- No runtime exploit, production incident, provider request, filesystem fault, performance benchmark or test failure was reproduced as part of this audit.
- A recommendation is not an implemented fix. A proposed regression test is not a test result.
- STATE-002 is explicitly **withdrawn as a standalone defect** because the delivery state store latches itself unsafe after write failure; do not reintroduce it as an independent P2 without new evidence.
- Positive controls in Section 5 and later addenda are intentional invariants to preserve, not a list of defects.
- The report is a handoff and review aid, not permission for the audit author to modify application source code.


## 23. Additional reliability and protocol review — 2026-12-31

### REQUEST-003 — transient request-file I/O errors are treated as invalid data and can delete valid dashboard actions

**Severity:** P2 · **Confidence:** source-confirmed error handling; actual deletion requires a metadata/read failure while removal of the directory entry still succeeds. Not runtime reproduced.

**Affected path:** `src/requests.rs::pending`.

Evidence:
- `pending` enumerates the spool with `read_dir(dir).into_iter().flatten().flatten()`. A failure to open the directory, or an error yielded for an individual directory entry, is silently discarded; the caller receives an empty or incomplete batch without an explicit spool-read error.
- For each selected JSON path, `metadata`, `read` and JSON deserialization are collapsed into one `Option<Request>` chain.
- Every `None` result follows the same branch: it logs “Ignoring invalid request file” and calls `remove_file`.
- Consequently, a transient metadata/read error or a permission error is indistinguishable from malformed JSON. On filesystems where the directory entry can still be removed, a valid, atomically-written request can be deleted without ever being applied.
- The current unit test deliberately verifies removal of malformed JSON, but it does not distinguish parse failure from filesystem failure.

**Impact:** a dashboard `Check`, `Forget`, `Added` or `Enable` action can disappear after a transient filesystem problem. A complete `read_dir` failure instead makes the scheduler behave as if no requests exist, with no direct error from `pending`. This is a control-plane reliability issue; it does not directly corrupt the delivery history.

**Recommendation:**
1. Separate directory enumeration, metadata, file read and JSON parse outcomes rather than flattening them into one `Option`.
2. Remove only files proven to be malformed, non-regular or deliberately over the configured size limit. Preserve files on transient I/O/permission errors and retry them.
3. Return a structured result from `pending` so the scheduler can log directory-level and per-file errors without losing the rest of the batch.
4. Consider quarantining malformed files rather than deleting them immediately, with a bounded quarantine retention policy.
5. Add fault-injection tests for read-dir failure, per-entry enumeration failure, metadata failure, read failure with successful unlink, malformed JSON and over-limit files. Assert that only the cases explicitly classified as invalid are removed.

**Validation status:** static source review only. No request spool was created or modified and no filesystem error was injected.

### RUNONCE-001 — one-shot execution ignores channel task panics and can exit successfully with incomplete work

**Severity:** P2 · **Confidence:** source-confirmed JoinSet error handling and CLI result mapping. Not runtime reproduced.

**Affected path:** `src/app.rs::App::run_once` → `src/main.rs` one-shot result handling.

Evidence:
- `run_once` starts enabled channels in a Tokio `JoinSet` and increments `checked` only for `Some(Ok(Ok(())))`.
- A task-level error `Some(Ok(Err(error)))` stops further scheduling through `stop`.
- A Tokio `JoinError` (including a task panic) is handled by `Some(Err(_)) => {}`. The source comment immediately above says “A panic ends the program”, but the code consumes the JoinError instead of propagating it or recording a failure.
- At loop completion, if no ordinary `Stop` error was recorded, `run_once` returns `Ok((checked, total))`, even when `checked < total`.
- The one-shot CLI path treats that `Ok` as success, prints `[Once] Completed {checked}/{total} channels.`, and returns a successful process exit code. The output shows the short count, but automation that relies on the exit code can incorrectly regard the incomplete run as successful.

**Impact:** a panic in a channel task can be hidden from the process exit status. CI, cron jobs, container health wrappers or scripts that use `xfeeder --once` may report success although one or more channels did not complete. This is distinct from SCHED-001: SCHED-001 concerns a panicked long-running task remaining in the scheduler's active set; this finding concerns one-shot completion reporting and exit semantics.

**Recommendation:**
1. Treat `JoinError` as a failed channel execution. Preserve panic versus cancellation classification and include the task/channel identity where available.
2. Return an error or an explicit partial-result type whenever any enabled channel did not complete.
3. Keep the human-readable `checked/total` count, but ensure the process exit code is non-zero for a panic or incomplete run unless cancellation was explicitly requested and documented as a separate outcome.
4. Reconcile the stale “panic ends the program” comment with the chosen behavior.
5. Add deterministic tests for one panicking task among successful tasks, a cancelled task, a normal channel error and all-success execution. Assert both the result and CLI exit mapping.

**Validation status:** static source review only. No channel task was panicked or cancelled and no one-shot command/test was run.

### STEAMNET-002 — protobuf varints and packed repeated IDs accept malformed or overflowing values

**Severity:** P2 · **Confidence:** source-confirmed parser behavior; downstream effect depends on malformed Steam response data. Not runtime reproduced.

**Affected path:** `src/steam_net.rs::varint`, `Fields::ids`, `Fields::id`, `Steam::info`.

Evidence:
- `varint` iterates shifts 0 through 63 in seven-bit increments. On the final shift it uses `checked_shl(63)`; Rust's checked shift validates the shift amount, not whether high value bits are discarded by the left shift. A tenth byte whose payload exceeds the single legal high bit can therefore be truncated into a u64 rather than rejected as overflow.
- `Fields::ids` parses packed repeated fields with `while let Some(n) = varint(&mut packed)`. If a packed field ends with a truncated or overlong varint, parsing stops and the already-decoded prefix is returned as if it were the complete list.
- `Fields::id` converts a u64 to u32 with `as`, silently discarding high bits rather than rejecting an out-of-range protobuf identifier.
- `Steam::info` consumes `body.ids(2)` and `body.ids(4)` for unknown AppIDs and package IDs. The product parser also obtains AppIDs and package IDs through `product.id(1)`.

**Impact:** malformed protobuf data can be accepted as a partial or aliased identifier set instead of failing the Steam response. A malformed packed list can omit IDs after the valid prefix; an out-of-range product ID can wrap to a different u32 AppID/package identifier. The source does not establish that Steam currently sends such responses or that an external attacker can control this authenticated Steam transport. Treat this as protocol-validation and data-integrity hardening, not a demonstrated remote exploit.

**Recommendation:**
1. Implement a strict u64 protobuf varint decoder: at most ten bytes, tenth-byte payload limited to 0 or 1, required termination, and explicit overflow rejection.
2. Make packed repeated-field decoding fallible and reject the containing message if any packed value is malformed; do not silently return a prefix.
3. Validate protobuf field numbers and application/package identifier ranges before narrowing conversions.
4. Keep parsing errors distinct from legitimate empty lists and surface them as a damaged Steam response.
5. Add unit cases for maximum valid u64, truncated varint, ten-byte overflow, unterminated varint, malformed packed tail, valid packed values and IDs above u32::MAX.

**Validation status:** static source review only. No Steam connection or malformed frame was generated.

### STEAMNET-003 — Steam INFO multipart responses have no aggregate byte or part-count budget

**Severity:** P2 · **Confidence:** source-confirmed per-message versus aggregate handling; resource impact depends on the number and size of multipart responses. Not runtime reproduced.

**Affected path:** `src/steam_net.rs::Socket` → `Steam::next` → `Steam::ask` → `Steam::info`.

Evidence:
- The WebSocket frame/message path enforces `LARGEST = 64 MiB` for an individual frame/message.
- `Steam::ask` starts a 30-second answer timeout, then repeatedly receives packets for the same job. For INFO replies, the `more` flag controls whether the loop continues.
- Every accepted response body is appended to `parts: Vec<Vec<u8>>`; there is no cumulative byte counter, maximum part count or aggregate response budget in `ask`.
- The 64 MiB limit therefore bounds one message, not the total of all INFO parts received during one answer.
- `Steam::info` then parses all returned parts and accumulates products in an `Info` object. Each product's content bytes are copied into a new `Vec<u8>` while the `parts` collection remains alive for the duration of the loop, increasing peak memory beyond the wire payload itself.
- App/package query chunk sizes limit the number of requested identifiers per question, but do not impose an aggregate response-byte ceiling for the multipart answer to one question or for the complete `info` operation.

**Impact:** a sufficiently large multipart INFO response can consume substantially more than 64 MiB, potentially exhausting memory before the 30-second timeout. The per-message cap and timeout do not constitute an aggregate memory bound. This is separate from STEAMNET-001, which concerns allocation amplification from many protobuf fields inside one bounded message.

**Recommendation:**
1. Track cumulative wire bytes and part count in `ask`; reject an answer once either explicit budget is exceeded.
2. Define separate, documented limits for app metadata and package metadata if their expected sizes differ.
3. Avoid retaining all raw multipart bodies when each part can be parsed and released incrementally.
4. Avoid copying large product payloads unnecessarily; account for decoded output allocations in the same budget.
5. Add tests for many individually-valid parts crossing the aggregate byte budget, too many tiny parts, a single part at the limit and a normal multipart answer below the limit.

**Validation status:** static source review only. No Steam response was fetched, no memory stress test was run and no benchmark/build/test command was executed.

### DASH-001 — dashboard buffers request bodies before rejecting unauthenticated API requests

**Severity:** P2 · **Confidence:** source-confirmed request ordering; aggregate denial-of-service impact depends on concurrent request volume and deployment exposure. Not load-tested.

**Affected path:** `src/dashboard.rs::Server::route`.

Evidence:
- The dashboard caps an individual request body at `MAX_BODY = 2 MiB`.
- `route` checks Host/Origin and obtains the authentication state, but then calls `to_bytes(body, MAX_BODY)` before dispatching the route.
- The generic unauthenticated API guard (`path.starts_with("/api/") && !authorized`) appears later in the route match, after the body has been fully read into memory and converted to a String.
- Login and the explicitly public health endpoints need unauthenticated access, but ordinary protected API endpoints do not need their bodies buffered before the authentication decision.
- The reviewed `serve` path uses `axum::serve(listener, app)`; this code does not add a dashboard-wide semaphore or explicit per-request body-read timeout around the pre-authentication buffering path.

**Impact:** an unauthenticated client can make the dashboard read and allocate up to 2 MiB per request before receiving the authentication rejection. The per-request limit prevents one arbitrarily large body, but it does not bound aggregate memory or slow-body occupancy across concurrent connections. This is a conditional resource-exhaustion exposure when the dashboard is reachable by untrusted clients; it is not an authentication bypass.

**Recommendation:**
1. Route and authorize protected API requests before consuming their bodies. Keep only the login endpoint and deliberately public endpoints on the unauthenticated body path.
2. Add a bounded global or per-client concurrency budget for body-reading requests, and a finite body-read deadline.
3. Keep the 2 MiB per-request limit as a second independent control.
4. Ensure rejected requests are drained or closed safely according to Hyper/Axum connection behavior without buffering the complete body.
5. Add tests proving protected unauthenticated requests are rejected without polling/buffering their body, while login and public health routes retain their intended behavior; add a bounded concurrency/slow-body test.

**Validation status:** static source review only. No dashboard server was started and no load or slow-client test was run.

### Follow-up implementation notes

- **REQUEST-003** should be fixed without weakening REQUEST-002's fairness design: malformed requests may be quarantined, but filesystem errors must not be interpreted as malformed JSON.
- **RUNONCE-001** should share a clear outcome model with the persistent scheduler, but do not conflate its one-shot exit semantics with SCHED-001's active-set cleanup defect.
- **STEAMNET-002** and **STEAMNET-003** are complementary: strict decoding prevents malformed data from being accepted; aggregate budgets prevent a sequence of individually-valid messages from exhausting memory.
- **DASH-001** is conditional on deployment exposure. A loopback-only dashboard behind a trusted local boundary has a smaller threat surface, but the code-level ordering still exists.


### STEAMNET-004 — one bounded Steam MULTI message can fan out into millions of heap-allocated Packet records

**Severity:** P2 · **Confidence:** source-confirmed parser fan-out and absence of an output-count limit; exact memory amplification depends on message composition. Not runtime reproduced.

**Affected path:** `src/steam_net.rs::unpack` → `Steam::next`.

Evidence:
- `Socket::receive` caps one complete WebSocket message at `LARGEST = 64 MiB`, including fragmented WebSocket frames.
- `unpack` recognizes Steam's MULTI message, optionally decompresses its packed body with a 64 MiB decompressed-output cap, then iterates length-prefixed nested messages.
- Every nested non-MULTI message is converted into a `Packet` and appended to an output `VecDeque<Packet>`.
- The recursion depth is limited to two, but there is no maximum number of nested messages, no cumulative packet-object budget and no limit on the number of entries appended to the output queue.
- The minimum accepted nested message consists of the 4-byte message number, 4-byte header length and an empty header/body. MULTI adds a 4-byte length prefix per nested message. A 64 MiB packed body can therefore contain millions of tiny syntactically accepted nested messages.
- Each packet allocates a `Packet` record and owns a `Vec<u8>` for its body, while the `VecDeque` itself also needs capacity. The memory footprint can be many times larger than the encoded MULTI body even though the wire/decompression cap is respected.

**Impact:** a single individually-bounded Steam message can trigger very large heap allocation and CPU work through packet fan-out. This is a distinct amplification dimension from STEAMNET-001 (many protobuf fields), STEAMNET-002 (malformed varint acceptance) and STEAMNET-003 (aggregate multipart INFO bytes).

**Recommendation:**
1. Add a shared decode budget to `unpack`: maximum nested packet count, total decoded packet bytes and optionally total parser work.
2. Reject a MULTI envelope before appending beyond the budget; propagate a clear damaged/oversized-response error.
3. Avoid retaining a large queue when the caller can consume decoded packets incrementally.
4. Include nested messages at the minimum accepted size in resource-budget tests; testing only large nested payloads will miss the worst object-count amplification.
5. Add boundary tests immediately below and above packet-count and decoded-byte limits, including compressed and uncompressed MULTI envelopes and nested MULTI depth.

**Validation status:** static source review only. No synthetic MULTI payload was sent and no allocation benchmark or test was run.

### External protocol/runtime references for this round

- [Protocol Buffers encoding guide](https://protobuf.dev/programming-guides/encoding/) — describes packed repeated scalar fields as a length-delimited sequence whose values are decoded until the payload is exhausted; every packed payload must therefore consist of complete values. This supports rejecting a malformed tail instead of silently returning a prefix.
- [Tokio JoinSet documentation](https://docs.rs/tokio/latest/tokio/task/struct.JoinSet.html) — documents that `join_next` returns `Result<T, JoinError>` and that the error can be inspected for task failure; one-shot callers should not discard that result.
- [Tokio JoinSet `join_next_with_id`](https://docs.rs/tokio/latest/tokio/task/struct.JoinSet.html#method.join_next_with_id) — exposes the task ID alongside the result, useful when associating a failed join with the channel task that panicked.
- The dashboard body-ordering finding is based on the checked-in route order and configured 2 MiB limit. It was not load-tested; treat aggregate memory impact as conditional, not as a reproduced denial-of-service.


### DELIVERY-007 — failure to remove a definitely-unsent journal record can leave it on disk as an ambiguous send

**Severity:** P2 · **Confidence:** source-confirmed cleanup error handling; duplicate/lost-delivery consequence requires a subsequent unclean termination before successful cleanup. Not runtime reproduced.

**Affected path:** `src/in_flight.rs::Journal::end`, `Journal::clear`, `Note::back` → `src/app.rs::App::flush` → startup `settle_left_posts`.

Evidence:
- `Note::back` is the explicit path for a request that was confirmed not to have been posted. It removes the Note's in-memory number and calls `Journal::end(number, false)`.
- `Journal::end(..., false)` removes the record from the in-memory map and rewrites the on-disk journal without it. If that rewrite fails, the method only logs a warning; the caller receives no error and the process continues with the in-memory record already gone.
- If the rewrite failed before the atomic rename, the old on-disk journal may still contain the record for the definitely-unsent request.
- `App::flush` calls `Journal::clear` after startup recovery has been settled. However, `Journal::clear` ignores the result of `remove(&self.path)`; failure to remove the stale file is not surfaced to shutdown or reflected in an unsafe-state flag.
- On the next startup, `Journal::left` reads the stale record as an ordinary in-flight post. With the default keep-as-sent policy, `settle_left_posts` can add its identity to delivery history even though the provider request was definitively not sent. This can suppress the notification permanently.
- The window is narrower if the process stays alive: a later journal rewrite or successful shutdown removal can repair the stale file. The problematic sequence is a failed cleanup followed by a crash/restart before repair.

**Impact:** a confirmed-unsent notification can be mistaken for an ambiguous send after restart and then marked as delivered under the default recovery policy. This is the reverse direction of DELIVERY-005: DELIVERY-005 can leave a phantom record when `begin` fails after rename; DELIVERY-007 can leave a stale record when `back` or final cleanup fails.

**Recommendation:**
1. Make removal of a definitely-unsent record a durability-critical operation. Do not silently downgrade its failure to a warning while allowing normal operation to continue.
2. Preserve an explicit outcome distinction between “provider outcome ambiguous” and “provider definitely did not accept the request”; recovery must not treat both as the same state.
3. Consider a journal format with durable state transitions/tombstones, so a failed deletion cannot cause a known-unsent post to be reclassified as ambiguous.
4. Make `Journal::clear` return its I/O result and have shutdown report/retain a recoverable failure state instead of ignoring it.
5. Add fault-injection tests for a failed `end(false)` rewrite, a failed final remove, process termination before retry, and subsequent startup under both default and `RetryUnconfirmed` policies. Assert that a definitely-unsent record is never silently settled as sent.

**Validation status:** static source review only. No journal file or filesystem fault was created, no process was terminated, and no delivery test was run.


## 24. Feed snapshot commit concurrency and cross-channel identity research (2026-12-31)

### FEEDSTORE-001 — concurrent checks can commit validators/body identity for a different feed snapshot (P2)

**Severity:** P2 · **Confidence:** source-confirmed split-lock update and concurrent scheduler path; the incorrect replay requires overlapping checks of the same URL with different responses. Not runtime reproduced.

**Affected path:** `src/app.rs::run_queue` / `App::check` → `src/feed.rs::Pipeline::fetch` / `Fetcher::save` → `src/state.rs::StateStore::set_feed_snapshot` → `src/feed_store.rs::FeedStore::put` → subsequent conditional fetch and saved-snapshot replay.

**Source evidence:**

1. `run_queue` runs multiple channel checks concurrently. It uses a Tokio `JoinSet`, chooses a channel while `running.len()` is below `MaxConcurrentChannels`, and spawns `worker.check(&channel, until)`. There is no global per-feed in-flight reservation around the entire fetch-and-save operation.
2. Within one channel, `Sites::of(&channel.feeds)` serializes duplicate URLs for that channel only. It is constructed inside `App::check`; it does not coordinate two independently-running channel checks.
3. `Settings.ShareFeeds` uses `Reads::fresh` to reuse a completed recent read. `Reads` stores completed reads in a mutex-protected map, but it does not reserve a URL while a fetch is in progress. Two channels that reach the same URL before either has called `Reads::note` can therefore both perform the request.
4. `StateStore::set_feed_snapshot` updates the in-memory `body_keys` map under its own mutex, releases that lock, and only then calls `self.feeds.put(url, items, change)`. The body key and the persisted feed record are not one atomic transaction.
5. `FeedStore::put` serializes the incoming items, checks whether they match the currently stored entries under the content mutex, releases the mutex, constructs a replacement `Entries` value outside the lock, and then reacquires the mutex to update the feed's validators/state and possibly its entries. The `known` decision is not revalidated in the second critical section.
6. If `known == true`, the second critical section deliberately leaves `feed.entries` untouched while still applying the caller's `change` closure to the state fields (including ETag and Last-Modified).

**Concrete interleaving:**

- The saved record initially contains items **A** and validators for response **A**.
- Check **A1** receives response A and enters `FeedStore::put`. It observes that the saved entries already equal A, sets `known = true`, and releases the content mutex before applying its validator update.
- Concurrent check **B** receives a different valid response B. It observes that B differs from the currently-saved A, prepares `Entries(B)`, then commits items B and B's validators.
- A1 now reacquires the content mutex. Its stale `known = true` decision means it does not replace the entries, so items B remain; however, it applies A1's validator/state closure. The resulting record can contain **items B with validators for response A**.
- The independently locked `body_keys` map can also end up reflecting a different interleaving from the record's item/validator update. Thus the in-memory body key used by `saved_body` / `SkipUnchangedBody` is not guaranteed to identify the body from which the stored items were parsed.

**Impact:**

A later conditional request can send the ETag belonging to A. If the origin answers 304, `fetch_core` treats the response as not modified and `saved_entries` replays the currently stored items B. XFeeder can therefore replay a snapshot that does not correspond to the validator that authorized the 304. A mismatched `body_keys` entry can also make the `SkipUnchangedBody` / settled-body optimization incorrectly regard a body as already parsed, or fail to recognize a genuinely unchanged body. Depending on timing, this can produce stale, skipped or wrongly attributed feed entries and can affect delivery history.

This is a concurrency/data-consistency defect, not evidence that a provider returned an invalid response. It requires two checks of the same feed URL to overlap and receive different bodies or validators. The scheduler and completed-read sharing code make that interleaving possible in principle; no live race has been reproduced.

**Recommendation:**

1. Make snapshot publication a single per-URL transaction covering the item list, ETag, Last-Modified, found-feed metadata, body key and body-key build marker.
2. At minimum, add a per-feed commit lock/generation token that spans the comparison and commit. A stale writer must re-check the current generation and must not apply validators if its item decision was based on an older snapshot.
3. Do not rely on the current two separate mutexes (`body_keys` and `FeedStore::content`) to establish cross-structure consistency. Either place the body key in the same feed record transaction or use a generation-tagged snapshot object whose components are published together.
4. Consider coalescing concurrent requests for the same normalized source URL across channels. This reduces duplicate traffic, but does not replace an atomic commit because other fetch paths and future callers may still race.
5. Preserve the existing behavior that validators are updated only for the response whose parsed items are stored. A response whose body is discarded as already known must not overwrite metadata for a different body.
6. Add deterministic concurrency tests using barriers rather than timing sleeps:
   - Initial snapshot A; writer A pauses after its `known = true` check; writer B commits B; resume A; assert that items, validators and body key still describe one coherent response.
   - Repeat with A and B both changing the body, and with an empty body / `None` body key.
   - Assert that a subsequent simulated 304 replays exactly the snapshot associated with the validator sent.
   - Run two channel checks for one shared URL while `Reads` has no completed entry; assert the storage layer remains correct even if both requests occur.
7. Add a test that verifies a stale commit cannot regress the feed's body generation or validator generation.

**Validation status:** static source review only. No worker, network request, test, build or benchmark was run. The interleaving above is derived from the lock scopes and caller concurrency; it has not been experimentally reproduced.

### Cross-channel identity and syndication-standard notes

This pass also re-checked the identity/deduplication boundary rather than treating a URL as a universal item identifier:

- RSS 2.0 defines `guid` as an opaque string chosen by the publisher. An aggregator may use it to identify new items; it must not assume a GUID is a URL when `isPermaLink="false"`. The checked-in implementation's explicit GUID aliases and separate link handling are therefore important compatibility behavior, not redundant normalization. Reference: [RSS 2.0.11 specification — GUID](https://www.rssboard.org/rss-2-0-11).
- Atom requires `atom:id` to remain stable across revisions, relocation and republication. Atom processors compare IDs character-by-character, case-sensitively, without dereferencing or URL-normalizing them. This is a reason not to casually lowercase or canonicalize arbitrary feed IDs. Reference: [RFC 4287, sections 4.2.6 and 4.2.6.1](https://www.rfc-editor.org/rfc/rfc4287).
- The report's existing `guid_aliases`, `stabilize_shared_links`, `adopt_former_identities` and `sync_guid_aliases` logic was inspected in this round. No additional standalone identity defect was added: the current implementation deliberately prefers a possible duplicate over silently swallowing an item when it cannot prove which formerly-shared link owner was sent.
- The identity rules must remain target-scoped. `App::pending` and `count_as_sent` use per-target history keys (`source::target`); a successful Discord delivery must not imply that Telegram, Slack, Mattermost or JSON delivery succeeded.

### Additional source areas reviewed in this round

- `src/shared.rs`: completed-read sharing and the absence of an in-flight reservation; this supports the concurrency precondition for FEEDSTORE-001.
- `src/app.rs`: concurrent channel scheduling, per-channel feed serialization, per-target pending state, feed-history persistence, first-run baseline, shared-link stabilization, GUID aliases, moved-entry adoption and digest/ordinary delivery transitions.
- `src/feed.rs`: conditional validators, 304 replay, unchanged-body recognition, page-to-feed discovery, failure replay, parser selection and snapshot save paths.
- `src/feed_store.rs`: custom snapshot deserialization, equality check, packed-entry creation, state update, atomic file replacement and save locking. The write lock serializes file writers; it does not serialize the earlier per-feed `put` comparison against concurrent mutations.
- `src/state.rs`: body-key loading, `saved_body`, validator updates, snapshot publication and feed-cache flush.
- `src/sent.rs`, `src/histories.rs`, `src/rerender.rs` and relevant portions of `src/deliver.rs`: sent-message retention, channel/feed history migration, rerender ownership, webhook confirmation and edit paths.

### External references checked

- [RSS 2.0.11 specification](https://www.rssboard.org/rss-2-0-11) — GUID is an opaque publisher-defined string; permalink semantics are controlled by `isPermaLink`.
- [RFC 4287 — The Atom Syndication Format](https://www.rfc-editor.org/rfc/rfc4287) — Atom IDs are permanent identifiers and are compared character-by-character.
- [Rust `File::sync_all` documentation](https://doc.rust-lang.org/std/fs/struct.File.html#method.sync_all) — file-content and metadata synchronization semantics; consulted as a durability reference, not as evidence of a new defect in the current snapshot path.
- [OWASP Webhook Security Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Webhook_Security_Cheat_Sheet.html) — persistent event identity and idempotent downstream effects; used as a general delivery design reference, not as a claim that XFeeder implements an inbound webhook receiver.


## 25. Entry relocation matching and snapshot-validator race follow-up (2026-12-31)

### FEEDSTORE-001 follow-up — all snapshot publication paths must share one generation boundary

The previous section described the stale `known` decision in `FeedStore::put`. A second pass through the full fetch pipeline found two additional publication paths that must be included in the same fix; they are not separate findings because they violate the same per-feed snapshot invariant.

**Additional source evidence:**

1. `StateStore::set_feed_snapshot` publishes `body_keys[url]` under the `body_keys` mutex before calling `FeedStore::put`. Those are two separate critical sections and two separate data structures. Concurrent writers can interleave the body-key update order differently from the feed-record commit order. Example: writer A publishes key A and pauses; writer B publishes key B and commits B; writer A then commits A. The in-memory key can now describe B while the persisted/in-memory feed record contains A.
2. The `fetch_core` unchanged-body branch calls `StateStore::set_validators` instead of `set_feed_snapshot`. `set_validators` updates ETag and Last-Modified under the feed-store mutex, but it does not verify that the body generation it validated is still the current generation. It can therefore race a different 200 response's snapshot commit and attach validators to a snapshot they did not validate.
3. `set_found_feed` can clear a page's prior entries and validator fields when the discovered feed address changes. That clear and the body-key removal are also separate from any in-flight fetch that may later publish a snapshot using the former discovery result. A stale fetch can therefore repopulate state after a newer discovery transition.
4. `FeedStore::save` writes each feed record as a cloned whole record in batches, so an individual record is not torn across its own fields by the file writer. This is a useful positive control. The defect is earlier: the in-memory publication can already have combined values from different response generations before the writer sees it.

**Required invariant for the implementation:**

For each configured source/page URL, the following must belong to one monotonically increasing generation (or one immutable snapshot object published atomically):

- the parsed entry array;
- ETag and Last-Modified;
- body key and build marker;
- discovered-feed URL and its validators;
- the identity of the response from which the parsed entries came.

Every write path, including a 200 response, a recognized unchanged body, a 304 replay, a feed-discovery transition, and a stale/failed response fallback, must either commit against the generation it observed or be rejected as stale. A per-URL fetch coalescer is useful but is not sufficient by itself: it does not protect against a discovery transition or another caller that bypasses the coalescer.

**Expanded deterministic tests:**

- Barrier-controlled interleaving of `set_feed_snapshot(A)` and `set_feed_snapshot(B)`; assert that item list, validators, body key and discovered-feed metadata all have one response generation.
- Barrier-controlled interleaving of `set_validators(A)` with `set_feed_snapshot(B)`; assert that A's validators cannot be attached to B's body.
- Barrier-controlled interleaving of `set_found_feed(new)` with an old in-flight fetch; assert that the old fetch cannot restore the old feed's validators or entries after the discovery generation changes.
- A simulated 304 must replay the exact snapshot whose validator was sent.
- Repeat after a save/flush and reopen, not only against in-memory state.

**Validation status:** static source review only. The races are inferred from lock boundaries and concurrent call paths; no test, build, network request or runtime reproduction was performed.

### MOVED-001 — generic relocation normalization conflates distinct resource URLs (P2)

**Severity:** P2 · **Confidence:** source-confirmed normalization behavior and source-confirmed delivery-history consequence; impact requires a feed to replace an old link with a distinct URL that collides under this normalization and also has the same title or date. Not runtime reproduced.

**Affected path:** `src/moved.rs::plain` → `moved::mark` / `by_address` → `formerIdentity` → `src/app.rs::adopt_former_identities` → per-target delivery history.

**Source evidence:**

1. `moved::plain` parses a URL, then builds a comparison key from `host`, `percent_decode_lossy(url.path())`, and query pairs.
2. It omits the URL port entirely. Two different services on the same host and path but different non-default ports therefore receive the same comparison key.
3. It percent-decodes the entire path, including reserved characters. In particular, `/a%2Fb` becomes `/a/b`. RFC 3986 §2.2 explicitly says a reserved character's percent-encoded form is not generally equivalent to the literal delimiter; decoding it can change interpretation.
4. It decodes query parameter names and values and reconstructs them by string concatenation (`format!("{name}={value}")`) without percent-encoding the decoded components. For example, a single value containing an encoded ampersand (`?tag=alpha%26beta`) can collapse to the same text as two query components (`?tag=alpha&beta`).
5. It sorts query pairs, although generic URI syntax does not establish that arbitrary application query parameters are order-independent.
6. It unconditionally strips `ref` along with known tracking keys. That assumption is not universally valid: `ref` can also be a content selector or resource identifier. The separate `src/addresses.rs` code deliberately preserves `ref` because it can be an author's attribution/commission marker, which is a useful indication that this parameter is not universally disposable.
7. In `moved::mark`, an address match is accepted when the old and new entry have the same title **or** the same date. The code then writes the old identity into `formerIdentity`. `adopt_former_identities` subsequently adds the new identity to the sent history whenever any former identity is already present. A false URL equivalence can therefore suppress a genuinely new item.

**Concrete collision examples:**

| Old URL | New URL | Why the current key can collide |
|---|---|---|
| `https://site.example/a%2Fb` | `https://site.example/a/b` | Reserved slash is decoded into a path separator |
| `https://site.example/post?tag=alpha%26beta` | `https://site.example/post?tag=alpha&beta` | Encoded ampersand becomes a query delimiter during reconstruction |
| `https://site.example/post?ref=part-a` | `https://site.example/post?ref=part-b` | `ref` is removed regardless of its application meaning |
| `https://site.example:8443/post` | `https://site.example:9443/post` | Port is omitted from the key |

These URLs can identify different resources. If a publisher removes the old item and adds a distinct item at the colliding URL with the same title or publication date, `by_address` can treat the new entry as the old one. The new identity is then recorded as already sent, preventing delivery.

This is not a claim that every URL pair in the table will be served differently by every origin. It is a claim that the generic normalization algorithm merges URLs whose generic URI components are not guaranteed to be equivalent.

**Recommendation:**

1. Do not percent-decode reserved characters in path segments. Normalize only percent-encoded unreserved octets, or compare the URL library's serialized path while preserving reserved escapes.
2. Include the effective port in the relocation key. Normalize only a scheme's default port where equivalence is defined.
3. Preserve query structure by using a structured representation that re-encodes each decoded key/value, or conservatively retain the raw query. Do not concatenate decoded values directly.
4. Do not reorder arbitrary query pairs unless a site-specific rule establishes order independence.
5. Treat `ref` as tracking only under an explicit, source-specific policy; preserve it by default in generic relocation matching.
6. Keep the existing conservative requirements around title/date and unique old/new matches, but do not let those checks compensate for an invalid URL equivalence relation.
7. Add regression tests for all four collision examples, plus control cases for genuinely equivalent host case, default ports, `www`, HTTP/HTTPS policy, unreserved percent-encoding and known tracking parameters.
8. Add an end-to-end history test: an old item is sent, a new distinct item with a colliding normalized URL but matching title/date appears, and the new item must remain pending rather than inheriting `formerIdentity`.

**Validation status:** static source review only. No live feed, message destination or test was exercised.

### Feed relocation controls reviewed

- Existing tests in `src/moved.rs` cover scheme/WWW changes, feed relocation, corrected links, GUID-based matching, shared links, and cases where similar addresses must not match.
- Those tests do not cover non-default ports, reserved percent-encoded path delimiters, encoded query delimiters, query-order sensitivity, or semantic `ref` parameters.
- The intended behavior—recognizing a publisher's genuine URL migration while avoiding false identity transfer—remains valid. The recommendation is to tighten the equivalence relation, not remove moved-entry support.

### External standards and implementation references

- [RFC 3986 §2.2–2.4 and §6](https://www.rfc-editor.org/rfc/rfc3986) — reserved characters, percent-encoding, path/query component semantics and URI normalization. A percent-encoded reserved delimiter is not generally interchangeable with the literal delimiter.
- [RFC 9110 — HTTP Semantics](https://www.rfc-editor.org/rfc/rfc9110) — validators describe the selected representation and conditional requests validate that representation; this supports the snapshot/validator generation invariant in FEEDSTORE-001.
- [Rust `std::sync::Mutex` documentation](https://doc.rust-lang.org/std/sync/struct.Mutex.html) — a mutex protects only the data guarded by that mutex; separate mutexes do not create one cross-structure transaction.

### Scope and confidence note

No new defect was added for Atom/RSS identifier case handling, timezone ordering, target-history separation, or the `FeedStore::write` batching algorithm. The source review found either deliberate behavior, existing safeguards, or insufficient evidence for a distinct issue. In particular, `FeedStore::write` clones each individual feed record as a whole; the snapshot inconsistency identified above is in concurrent in-memory publication before persistence, not a torn JSON record produced by the file writer.


## 26. Fragment-sensitive delivery identity (2026-12-31)

### IDENTITY-001 — link fragments are discarded even when they identify distinct feed items (P2)

**Severity:** P2 · **Confidence:** source-confirmed normalization and history lookup; impact depends on a publisher using fragment-based routing to identify separate resources and the feed no longer listing the earlier item alongside the newer one. Not runtime reproduced.

**Affected path:** `src/text.rs::normalize_link` → `text::entry_identity` → `src/app.rs::pending` / per-target delivery history. The same normalizer is also used by `src/parsers.rs::mark_shared_links` and `mark_same_link_and_guid`.

**Source evidence:**

1. `normalize_link` unconditionally calls `url.set_fragment(None)` before returning the URL identity. It does this for every parsed URL, without considering the publisher's URL scheme or fragment-routing convention.
2. `entry_identity` uses `sourceLink` (or `link`) as the primary identity and returns the normalized URL when non-empty. Therefore a linked entry's fragment is discarded from its delivery identity.
3. The special-case that restores a fragment applies only when the identity comes from a GUID because the entry has no link. It does not preserve a fragment on an actual `link` / `sourceLink`.
4. The parser does have a mitigation for multiple entries visible together: `mark_shared_links` and `mark_same_link_and_guid` can assign an `identityKey` to entries that collide after normalization but have distinct GUIDs or different title/snippet fingerprints. This does not resolve a one-at-a-time feed transition where the former entry has already left the current list before the new fragment URL appears.
5. The resulting identity is used by the normal pending/history path. If the prior item was recorded under the fragmentless identity, a later distinct item at another fragment can be classified as already sent for that source/target and never become pending.

**Concrete scenario:**

- First poll lists `https://example.test/#/article/alpha`, with no GUID and no overlap with other entries. Its identity becomes `https://example.test/`.
- Later poll lists `https://example.test/#/article/beta`, also with no GUID, after alpha has rolled out of the feed. Its identity also becomes `https://example.test/`.
- The old identity is already in the target's history, so the new resource can be suppressed as a duplicate.

This is not a claim that ordinary HTML anchor fragments always represent distinct server resources. The problem is that generic URI syntax permits fragments to identify a secondary resource, and client-side routers commonly use the fragment as a route. The normalizer currently assumes every fragment is disposable.

**Existing coverage and limits:**

- `src/text.rs` tests assert that a normal article link such as `https://a.pl/x?...#top` loses its fragment. That is a valid canonicalization for ordinary in-page anchors, but it does not cover fragment-routed application URLs.
- A separate test intentionally preserves a GUID fragment for link-less entries (`.../changelog#v1`), demonstrating that fragment-bearing identifiers are already meaningful in another identity path.
- Parser duplicate handling protects some cases where colliding entries coexist in one parsed list. It does not establish safety for successive snapshots with no overlap.

**Recommendation:**

1. Avoid globally dropping fragments from delivery identity. Preserve them by default, or introduce a narrowly scoped fragment policy that distinguishes ordinary anchor fragments from known route-bearing forms (for example `#/`, `#!/`, or an explicit source-specific rule).
2. Keep any existing normalization for known publisher patterns only where there is evidence that the fragment is presentation-only.
3. Ensure the change is migration-safe: existing histories may contain fragmentless identities. When a feed supplies both old and new forms, use a conservative alias/migration rule rather than silently making every existing post new.
4. Add tests for two successive one-entry feed snapshots with distinct hash routes and no GUID; assert that the second entry remains pending. Add controls for ordinary `#top` anchors, GUID-only fragment identities, and two fragment-routed entries coexisting in one list.
5. Re-check the parser's shared-link disambiguation after changing the normalizer, since it deliberately relies on the same identity function.

**Validation status:** static source review only. No test, build, live feed or delivery destination was exercised. The suppression outcome follows from the source identity and history flow; it has not been experimentally reproduced.

**Standards reference:** [RFC 3986, sections 3.5 and 6](https://www.rfc-editor.org/rfc/rfc3986) describes a fragment as identifying a secondary resource and treats fragment handling as part of URI reference semantics. It does not say that all fragments are disposable for application-level identity.



## 27. Relocation matching uses only an 80-character text prefix (2026-12-31)

### MOVED-002 — repeated boilerplate can make distinct entries inherit old delivery identities (P2)

**Severity:** P2 · **Confidence:** source-confirmed comparison rule and source-confirmed history consequence; the false match requires two entries to share the selected 80-character alphanumeric prefix and satisfy one of the relocation candidate keys. Not runtime reproduced.

**Affected path:** `src/moved.rs::text_start` → `same_text` / `by_date` / `by_title` → `formerIdentity` → `src/app.rs::adopt_former_identities` → per-target delivery history.

**Source evidence:**

1. `text_start` selects `contentSnippet` if it is non-empty, otherwise `contentText`.
2. It filters the selected text to alphanumeric characters and takes only the first `START = 80` characters. Punctuation, whitespace and every character after that prefix are discarded.
3. `same_text` treats two entries as having the same text when these prefixes are equal. It does not compare the rest of either body, total length, or a suffix.
4. This predicate is used by both the date-keyed relocation path (`by_date`) and title-keyed relocation path (`by_title`). Those paths are specifically used when a publisher changes entry addresses.
5. Once a pair is accepted, `mark` stores the old delivery identity in `formerIdentity`. `adopt_former_identities` can then add the new identity to the delivery history, so a false positive is not merely cosmetic: it can suppress the new entry.

**Concrete scenario:**

- A publisher moves or rewrites a feed and changes the links for two posts.
- Both posts have the same title (for example, a recurring “Release notes” heading) or the same publication date, and their snippets begin with the same standard boilerplate: “We are pleased to share the latest update. This release includes…”.
- The first 80 alphanumeric characters are identical, but the actual version number, product, affected component or substantive announcement appears after that prefix and differs.
- The relocation matcher sees identical `text_start` values and can pair the new entry with the old one.
- The new URL is assigned the old identity as a former identity; a destination that already received the old entry may therefore never receive the distinct new announcement.

The collision does not require byte-identical content. It is enough for the first 80 alphanumeric characters to match. Removing all punctuation and whitespace makes the comparison still coarser: for example, formatting changes do not matter, but neither do differences that occur only after the prefix.

**Existing coverage and limits:**

- `src/moved.rs` tests that entries with the same title but clearly different short snippets (“Part 1”, “Part 2”, etc.) are not matched. This is a useful control.
- The current tests do not exercise two long bodies with a shared boilerplate prefix of at least 80 alphanumeric characters and distinct content after that prefix.
- The tests also do not show that a same-title/same-date relocation candidate remains distinct when its first 80 normalized characters match but later content differs.
- The issue is separate from MOVED-001: MOVED-001 concerns false URL equivalence; this finding concerns false content equivalence after a URL or feed migration has already produced a candidate pair.

**Recommendation:**

1. Do not treat equality of a short prefix as proof that two full entry bodies are the same.
2. Prefer a bounded but stronger comparison: normalize the complete bounded content field and compare its full digest together with its length, or compare multiple separated regions (prefix and suffix) with explicit minimum-content requirements.
3. If the purpose is to tolerate edits to a post while recognizing its migration, use a similarity rule with a documented threshold and independent signals; do not make a single common introduction decisive.
4. Keep the existing memory/CPU budget explicit. The implementation can hash a bounded content window or use a bounded streaming digest; it does not need to retain unbounded feed text.
5. Where content is too short, absent, or boilerplate-only, require a stronger independent identifier (unique GUID, stable slug, or an unambiguous date/title pair) rather than falling back to a short prefix.
6. Add regression fixtures with: (a) identical first 80 alphanumeric characters but different suffixes; (b) identical prefix with different version/product identifiers after character 80; (c) genuinely identical content with formatting-only changes; (d) very short snippets; and (e) repeated titles on the same date.
7. Add an end-to-end history test proving that a distinct item with a colliding prefix is not assigned the old `formerIdentity` and remains pending for the destination.

**Validation status:** static source review only. No tests, builds, live feeds or message destinations were exercised. The false-match path follows from the prefix comparison and history adoption code; no runtime reproduction was performed.

**Relevant implementation references:**

- [Rust `url::Url` API](https://docs.rs/url/latest/url/struct.Url.html) — the URL crate exposes distinct parsed path, query and fragment components; this is relevant background for keeping URL identity and content identity separate.
- [RFC 3986](https://www.rfc-editor.org/rfc/rfc3986) — generic URI normalization does not define content similarity; application-level relocation matching must avoid assuming that a short textual prefix uniquely identifies a resource.



## 28. Cross-feed deduplication truncates titles before deciding identity equivalence (2026-12-31)

### ONCE-001 — distinct syndicated items can be suppressed by a shared 160-character title prefix (P2)

**Severity:** P2 · **Confidence:** source-confirmed normalization and suppression path; a false positive requires the same normalized entry identity in two feeds and titles whose first 160 normalized characters are equal while their remaining titles differ. Not runtime reproduced.

**Affected path:** `src/once.rs::words` → `Post::new` / `same_entry` → `Posted::by_another` → `App::leave_out_posted` / `Digested::same` → `count_as_sent` → destination history.

**Source evidence:**

1. `once::words` splits a title on non-alphanumeric characters, lowercases every word, joins them with one space, and then takes only the first `TITLE = 160` Unicode scalar values.
2. Both the in-memory `Post::new` representation and `same_entry` use this truncated title representation. Equality therefore means equality of the first 160 normalized characters, not equality of the complete title.
3. `same_entry` considers two entries the same when their entry identity is equal and non-empty and their normalized titles pass `same`; the giveaway exception is a separate special case.
4. `Posted::by_another` uses the same shortened title in its comparison of posts remembered from other feeds. The persisted `sent.json` fallback also calls `same_entry`.
5. In `App::leave_out_posted`, a positive result is converted into destination history by `count_as_sent`. The item is then removed from the pending delivery list for that target.

**Concrete scenario:**

- Two feeds syndicate or independently expose the same canonical article URL, so the normalized entry identity is the same.
- Their titles share a long common prefix, such as a recurring release-note or security-advisory title with product/version/affected-component details appended near the end.
- Both titles normalize to the same first 160 alphanumeric characters; after character 160 one says “for Product A / version 4.2” and the other says “for Product B / version 7.1”.
- The title comparison cannot observe that suffix. If the first feed has already been posted to a target, the second feed's distinct entry can be classified as already posted and added to that feed's history without delivery.

This is not a claim that two entries with merely similar titles are always merged: the same normalized identity is also required (except for the explicit giveaway path). The risk is concentrated in multi-feed configurations where two distinct records share a canonical URL/GUID-derived identity but carry materially different full titles, and in titles whose distinguishing information appears after the truncation boundary.

**Why the current tests do not close this case:**

- Existing `once.rs` tests cover exact matches, title additions/prefixes, short ambiguous titles, different channels/targets and giveaways.
- They do not exercise two distinct full titles that differ only after the 160-character normalized prefix while sharing an entry identity.
- The current test that protects “Update 1.2.3.4” from “Update 1.2.3.45” covers a short whole-word distinction, not the truncation boundary.

**Standards and feed-model context:**

RSS 2.0 defines `guid` as a publisher-provided item identifier and explicitly leaves its syntax and uniqueness policy to the publisher. A `guid` with `isPermaLink="false"` is not necessarily a URL; RSS `link` and `guid` are not universally interchangeable. Atom similarly defines an entry ID as a persistent identifier, with two entries sharing an ID only when they represent the same entry. Consequently, cross-feed deduplication should treat identity as a strong signal but should not let a lossy title prefix silently overrule contradictory full-entry metadata. See [RSS 2.0 specification](https://www.rssboard.org/rss-specification), [RSS Best Practices Profile](https://www.rssboard.org/rss-profile), and [Atom introduction / entry ID guidance](https://validator.w3.org/feed/docs/atom.html).

**Recommendation:**

1. Compare complete normalized titles, or compare a bounded full-title digest plus length. Do not truncate before equality testing.
2. Keep any display-oriented title shortening separate from the identity/deduplication representation.
3. If memory is the reason for compact storage, store a stable digest of the complete normalized title and (optionally) its length rather than its first 160 characters.
4. Preserve the same identity requirement; do not broaden matching to title-only equality, which would create a much larger false-positive surface.
5. Where two feeds share a URL but disagree on full title, author, date, GUID or substantive content, prefer a conservative “not proven duplicate” result unless a publisher-specific alias rule confirms the relationship.
6. Add regression cases for: (a) identical first 160 normalized characters with different suffixes; (b) a version/product distinction after character 160; (c) harmless punctuation/case differences in otherwise identical full titles; (d) one title being a genuine publisher-added prefix; (e) identical canonical link but different GUIDs; and (f) the same cases through both normal delivery and digest aggregation.
7. Assert not only that the matcher returns false, but that `leave_out_posted` does not call `count_as_sent` for the distinct entry and the target still receives it.

**Validation status:** static source review only. No tests, builds, live feeds or delivery targets were exercised. The suppression path is visible in source; the collision scenario was not reproduced at runtime.

**Implementation references:**

- `src/once.rs`: `TITLE`, `words`, `same_entry`, `Posted::by_another`.
- `src/app.rs`: `Digested::same`, `leave_out_posted`, `count_as_sent`.
- `src/sent.rs`: persisted delivery records used by the webhook fallback in `Posted::by_another`.



## 29. Cross-feed deduplication can ignore distinct publisher GUIDs when a link is shared (2026-12-31)

### ONCE-002 — title containment plus link-first identity can suppress a different syndicated item (P2)

**Severity:** P2 · **Confidence:** source-confirmed identity precedence, parser-local disambiguation, title matcher and delivery-history suppression; the concrete false-positive requires separate feeds to expose distinct entries at the same normalized link and titles with a shared phrase of at least ten normalized characters. Not runtime reproduced.

**Affected path:** `src/text.rs::entry_identity` → `src/parsers.rs::finish` / `mark_shared_links` → per-feed identity → `src/once.rs::same_entry` / `same` → `Posted::by_another` → `App::leave_out_posted` → `count_as_sent`.

**Source evidence:**

1. `entry_identity` prefers `identityKey`; absent that, it chooses `sourceLink` or `link` before it considers `guid`. When a link exists, the GUID is not part of the resulting identity.
2. `parsers::finish` calls `mark_shared_links` and `mark_same_link_and_guid` on the entries in one parsed feed. These functions can distinguish multiple entries with a shared link inside that one feed by assigning an `identityKey`.
3. That disambiguation is feed-local. If feed A contains one item at a landing-page URL and feed B contains a different item at that same URL, neither parser invocation sees a repeated link within its own list. Both entries can therefore retain the same link-derived identity even when their GUIDs differ.
4. `once::same_entry` accepts equal non-empty identities when `same(words(title_a), words(title_b))` succeeds.
5. The `same` helper does more than allow a feed-name prefix: it accepts equality, or any shorter normalized title of at least ten characters that appears as a whole-word phrase anywhere inside the longer normalized title. It does not require the phrase to be at the beginning, nor compare GUIDs, publication dates, authors or body content.
6. `Posted::by_another` applies this comparison to posts remembered from another feed. For webhook destinations, its persisted-history fallback calls the same `same_entry` predicate.
7. `App::leave_out_posted` converts a positive match into history with `count_as_sent`, then removes that target from the pending delivery list. This can suppress delivery of the second item rather than merely group its display.

**Concrete scenario:**

- Feed A is a vendor's “latest updates” feed and emits an item whose `link` is a general changelog landing page. Its GUID identifies release 4.2 and its title is “Security advisory”.
- Feed B is a separate section feed that also links to that same changelog landing page, but its GUID identifies a different advisory or release. Its title is “Security advisory: Product X remote code execution fixed”.
- Each feed contains only one item with that landing-page link, so the parser's per-feed duplicate-link pass does not create an `identityKey` for either item.
- Both delivery identities are now the normalized landing-page URL. The normalized title “security advisory” is at least ten characters and occurs as a whole-word phrase inside the longer title.
- If the first feed has already posted to the target, `OncePerChannel` can treat the other item as the same post and record it as sent without sending it.

The example is intentionally conditional: the publisher must reuse the same normalized link for distinct entries, and the titles must satisfy the current phrase rule. This is a plausible RSS pattern because `link` can identify a related article/page rather than uniquely identify the syndicated item; RSS explicitly recommends a separate `guid` for unique item identity and says the relationship between `link` and `guid` varies by publisher.

**Standards context:**

- RSS 2.0 defines `guid` as a string that uniquely identifies the item, with uniqueness established by the feed publisher. It explicitly says that `guid` need not be a URL when `isPermaLink="false"`, and that `link` and `guid` are not always the same: in some systems, `link` points to a longer article while `guid` identifies the feed entry. See [RSS 2.0 specification — guid](https://www.rssboard.org/rss-2-0-11). 
- Atom RFC 4287 defines `atom:id` as a permanent, universally unique identifier for an entry and says it remains unchanged when an entry is syndicated, relocated or republished. See [RFC 4287 §4.2.6](https://www.rfc-editor.org/rfc/rfc4287#section-4.2.6).

**Why current safeguards are insufficient:**

- `mark_shared_links` and `mark_same_link_and_guid` are valuable for repeated links within one fetched feed. They do not provide cross-feed identity reconciliation.
- The current `OncePerChannel` title comparison deliberately tolerates source-added title prefixes, but its “phrase anywhere” rule is broader than a prefix rule.
- The delivery matcher does not use a distinct non-empty GUID as a contradiction to equal link-derived identities.
- Existing tests cover title similarity and per-channel suppression, but do not cover two separate parser invocations where each has a single item at the same link with different GUIDs and a title phrase collision.

**Recommendation:**

1. Preserve a publisher's non-empty GUID/Atom ID as an independent identity signal even when a link exists. Do not silently discard it at the cross-feed deduplication boundary.
2. Keep the delivery identity and the display/navigation link as separate concepts. A shared landing page must not automatically mean shared entry identity.
3. When both records have distinct non-empty publisher IDs, treat them as different unless a deliberate source-specific alias rule establishes equivalence.
4. If GUIDs are absent, use a conservative combination of normalized link, full title, date and/or bounded content fingerprint. Do not use a short phrase anywhere in a longer title as sufficient proof of sameness.
5. Narrow the title-prefix accommodation to a genuine leading source prefix, or require stronger independent evidence before title containment can suppress delivery.
6. Make the parser's duplicate-link disambiguation contract explicit across feeds, not just within a single `finish` invocation. If cross-feed reconciliation is needed, retain the original GUID in the normalized entry model and compare it at the `OncePerChannel` layer.
7. Add tests for: (a) same link, different GUIDs, one item per feed; (b) same link, same GUID, title with a site prefix; (c) same link, distinct GUIDs, one title phrase embedded mid-title; (d) same link and GUID with genuinely equivalent titles; (e) same link but empty GUID; and (f) the webhook persisted-history fallback.
8. Add an end-to-end assertion that a distinct-GUID item remains pending and is delivered to a target even after the first feed's related item was posted.

**Validation status:** static source review only. No tests, builds, live feed requests or delivery targets were exercised. The source path is confirmed; the example is a constructed scenario, not an observed publisher incident.

**Implementation references:**

- `src/text.rs`: `entry_identity`.
- `src/parsers.rs`: `finish`, `mark_shared_links`, `mark_same_link_and_guid`.
- `src/once.rs`: `same_entry`, `same`, `Posted::by_another`.
- `src/app.rs`: `leave_out_posted`, `count_as_sent`.

**External references:**

- [RSS 2.0.11 specification](https://www.rssboard.org/rss-2-0-11) — GUID uniqueness and distinction between GUID and link. 
- [RFC 4287, Atom Syndication Format](https://www.rfc-editor.org/rfc/rfc4287#section-4.2.6) — persistent entry identifier semantics. 


## 30. GUID identity is passed through URL tracking cleanup (2026-12-31)

### ONCE-003 — distinct URL-shaped publisher GUIDs can collapse after tracking-parameter stripping (P2)

**Severity:** P2 · **Confidence:** source-confirmed transformation and identity use; concrete collision depends on a publisher assigning distinct GUID strings that differ only in a parameter XFeeder currently classifies as tracking. Not runtime reproduced.

**Affected path:** `src/text.rs::entry_identity` → `normalize_link` → feed history identity / `OncePerChannel` / sent-history lookup.

**Source evidence:**

1. `entry_identity` first checks `identityKey`, then chooses `sourceLink` or `link`. Only when no truthy link exists does it fall back to `guid` (`from_guid = !truthy(link)`).
2. The selected value, including a GUID-only value, is passed through `normalize_link`.
3. `normalize_link` parses URL-shaped values, removes the fragment, and removes all query keys beginning with `utm_`, plus the explicit list `utm_name`, `fbclid`, `gclid`, `yclid`, `mc_cid`, `mc_eid`, `ref`, and `utm_source`.
4. The code has a special restoration path for a GUID fragment: if the original GUID contains a non-empty fragment and the normalized URL no longer does, `entry_identity` appends that fragment. There is no corresponding restoration or preservation of removed query parameters.
5. The existing `guid_fragments_keep_link_less_entries_apart` test proves that GUID fragments are intentionally significant and retained. The `link_normalization` test proves that tracking query parameters are removed from URLs. There is no corresponding test establishing that opaque GUID query data is preserved.
6. The resulting identity is used by delivery history and cross-feed duplicate suppression. `Posted::by_another` compares identities and titles, including a persisted `sent.json` fallback for webhook targets; a false identity collision can therefore contribute to an item being treated as already delivered.

**Concrete collision scenario:**

A publisher emits two different RSS items without a `link`, with GUIDs:

- `https://feed.example/item?id=101&utm_source=release-a`
- `https://feed.example/item?id=102&utm_source=release-b`

This exact pair does **not** collide because the meaningful `id` parameter survives. The risk is specifically where the publisher uses a parameter currently stripped by the tracking policy as part of the GUID's uniqueness, for example:

- `https://feed.example/item?utm_source=release-a`
- `https://feed.example/item?utm_source=release-b`

Both are URL-parsed, and both lose their only query parameter. They normalize to `https://feed.example/item`; with no fragment to restore, `entry_identity` returns the same identity for both GUIDs. If their titles also satisfy the existing `OncePerChannel` title matcher, the later item can be suppressed and counted as sent.

This is not a claim that `utm_source` is commonly used as a publisher GUID discriminator. It is a deterministic collision for a standards-permitted GUID value, and it demonstrates that the generic URL-cleanup policy is not safe to apply to an opaque identifier without knowing its semantics.

**Standards context:**

- RSS 2.0 says a GUID is a string that uniquely identifies the item, that there are no syntax rules for it, and that aggregators must view it as a string. Its `isPermaLink="false"` value explicitly allows a value that cannot be assumed to be a URL. See [RSS 2.0.11 — GUID](https://www.rssboard.org/rss-2-0-11).
- RFC 3986 §3.4 explains that a URI query component can contain data used to identify a resource. Whether a parameter is tracking metadata or semantically significant cannot be decided from generic URI syntax alone. See [RFC 3986 §3.4](https://www.rfc-editor.org/rfc/rfc3986#section-3.4).
- Atom uses `atom:id` as a permanent, universally unique entry identifier, and requires it to remain unchanged when an entry is syndicated, relocated, republished, exported or imported. See [RFC 4287 §4.2.6](https://www.rfc-editor.org/rfc/rfc4287#section-4.2.6).

**Why the current special case is incomplete:**

The explicit fragment-preservation logic shows that the project already recognizes that a GUID can be URL-shaped while its suffix remains identity-bearing. Query components can carry the same kind of identifying information. Applying tracking cleanup to a GUID silently assumes that the same query-key names are non-semantic in every publisher's identifier namespace. RSS does not grant that assumption.

The issue is narrower than general link normalization: removing tracking parameters from a user-facing article link may be a reasonable product policy; applying that same transformation to a publisher-defined identifier is a separate identity-policy decision.

**Recommendation:**

1. Treat a publisher GUID / Atom ID as an opaque identity value by default. Do not pass it through link-oriented tracking cleanup.
2. Keep separate helpers and types for (a) canonicalizing a navigational link and (b) preserving/normalizing a publisher identity. Avoid a shared string helper that erases identifier components.
3. If backward compatibility requires normalizing URL-shaped GUIDs, do so only when the feed explicitly declares permalink semantics and after documenting which canonicalization rules are safe. Even then, do not assume query keys such as `ref` or `utm_*` are always ignorable in a GUID.
4. Preserve the existing legacy identity behavior for already-delivered items through explicit aliases/migration, rather than silently changing the identity of every existing GUID record.
5. Add regression tests for GUID-only entries differing by `utm_source`, `utm_medium`, `ref`, `fbclid`, ordinary semantic query keys, fragments, and opaque non-URL GUIDs. Include a test showing that a normal article `link` still receives intended tracking cleanup.
6. Add a cross-feed delivery test: first GUID is posted, second distinct GUID differs only by a stripped parameter, and the second must remain pending rather than be counted as sent.
7. Document the identity precedence and the role of `isPermaLink`; the current normalized entry model should retain that metadata if implementation needs to distinguish GUID forms.

**Validation status:** static source review only. No tests, builds, live feeds or delivery targets were exercised. The transformation and downstream identity use are confirmed from source. The two GUID values above are a constructed standards-compatible collision scenario, not an observed publisher incident.

**Implementation references:**

- `src/text.rs:4004-4043`: tracking-key list and `normalize_link`.
- `src/text.rs:4101-4144`: `entry_identity`, including GUID fallback and fragment restoration.
- `src/text.rs:4473-4489`: existing GUID-fragment regression coverage.
- `src/text.rs:5980-5995`: generic link-normalization tests.
- `src/once.rs:160-202`: in-memory and persisted cross-feed duplicate matching.
- `src/app.rs:1512-1572`: a positive cross-feed match is counted as sent and removed from pending delivery.

**External references:**

- [RSS 2.0.11 specification](https://www.rssboard.org/rss-2-0-11) — GUID is a publisher-defined unique string; `isPermaLink="false"` need not be a URL.
- [RFC 3986 §3.4](https://www.rfc-editor.org/rfc/rfc3986#section-3.4) — query data may identify a resource.
- [RFC 4287 §4.2.6](https://www.rfc-editor.org/rfc/rfc4287#section-4.2.6) — persistent Atom entry identity.


## 31. Cancellation can strand a journal record for a request that never left the process (2026-12-31)

### DELIVERY-008 — SendJournal transitions are not cancellation-safe (P2)

**Severity:** P2 · **Confidence:** source-confirmed mutation order, await boundaries, cancellation/abort path and startup recovery behavior. The exact timing window was not reproduced at runtime.

**Affected path:** App::note → Note::out → Journal::begin / Journal::write → http::post_inner → shutdown cancellation / task abort → Journal::left → App::settle_left_posts.

**Source evidence:**

1. App::note creates a Note for ordinary and digest delivery unless dry-run or Settings.SendJournal: false. The setting is on by default.
2. In http::post_inner, the request calls note.out().await before it calls request.send(). Therefore, while Note::out is still pending, the HTTP request has not yet been dispatched by this code path.
3. Journal::begin acquires the async writing mutex, increments the sequence, inserts the post into the in-memory posts map, and then awaits self.write(). The rollback that removes the inserted map entry exists only in the ordinary written.is_err() branch after that await.
4. Journal::write snapshots the map and awaits tokio::task::spawn_blocking(... write_atomic ...). If the async caller is dropped while waiting, control never returns to begin to execute its error rollback. Tokio documents that already-started spawn_blocking tasks cannot be aborted; dropping the async caller therefore does not provide transactional rollback of the disk write.
5. The same cancellation gap exists in the negative completion path: Journal::end(number, false) removes the record from the in-memory map first, then awaits the writing mutex and a disk rewrite. If the future is cancelled before the rewrite completes, the old on-disk journal can still contain the record that was just removed in memory.
6. Note::back takes the note number out of its own mutex before awaiting Journal::end(..., false). If that future is cancelled, the note no longer retains the number for a later retry of the cleanup.
7. The caller does invoke note.back().await after a delivery result that is not Sent::Yes or Sent::Unconfirmed, but that cleanup is itself an await and is not protected against task abortion.
8. The scheduler has a concrete forced-abort path. On shutdown it waits for the configured network grace period; after that it cancels the app, waits up to another two seconds for running channel tasks, then calls running.abort_all(). A task can consequently be dropped while it is in Note::out or Note::back.
9. At startup, Journal::left reads whatever remains in cache.sending.json. settle_left_posts interprets every remaining record as a post whose outcome is unknown. Unless Settings.RetryUnconfirmed: true, it adds those IDs to delivery history and persists them as sent. The journal format has no state that distinguishes “durably prepared, but request never started” from “request may have reached the remote service”.

**Concrete failure scenarios:**

**A. Cancellation during journal begin (definite non-dispatch):**

- A channel task starts delivery and reaches note.out().await.
- Journal::begin inserts the post in memory and begins the atomic journal write.
- The scheduler reaches its shutdown deadline and aborts the channel task before begin returns. The subsequent request.send() is never reached.
- The spawn_blocking write may still finish, leaving the record in cache.sending.json, while the cancelled begin never performs its rollback and Note::out never stores the number.
- On the next start, the journal record is indistinguishable from an actually dispatched request. With the default non-retry policy, XFeeder records the item as sent and can permanently skip a delivery that never left the process.

**B. Cancellation while undoing a definitely-unsent request:**

- A request returns a result that proves it was not sent, so the caller invokes note.back().await.
- Journal::end(false) removes the record in memory, but is cancelled while waiting for the writer lock or before its disk rewrite completes.
- The on-disk journal still contains the prior record. Startup treats it as an unknown outcome and, with the default policy, records it as sent. A request that was explicitly classified as not sent can therefore be suppressed on the next run.

These scenarios do not mean every shutdown or every failed request loses a post. They require cancellation to intersect the journal transition window. The forced-abort path makes that window reachable under slow disk I/O, lock contention or a task that does not finish inside the shutdown grace period.

**Impact and severity rationale:**

- This is a delivery-integrity issue, not merely stale diagnostic state: the journal is deliberately authoritative for recovery and settle_left_posts converts a leftover record into durable sent history by default.
- The failure mode is false-positive delivery history (at-most-once bias applied to a request known not to have been dispatched), which means a user can miss a notification without a corresponding successful remote send.
- Settings.RetryUnconfirmed: true changes recovery to retry rather than keep as sent, but that setting trades this loss mode for possible duplicate delivery when a request really did reach the remote service. It does not repair the missing distinction in the journal.
- This is separate from DELIVERY-007: that finding concerns a failed persistence attempt when removing a definitely-unsent record; this finding concerns cancellation dropping the async transition before it reaches its normal completion/rollback branch.

**Why existing safeguards do not close the gap:**

- write_atomic makes a completed file replacement atomic and durable; it does not make the surrounding in-memory mutation plus async wait plus rollback one cancellation-safe transaction.
- A Tokio async mutex serializes writers, but FIFO ordering is not a transaction guarantee. Tokio's cancellation-safety documentation defines cancellation in terms of dropping an unfinished future; the journal methods have side effects before their awaited work completes.
- The fact that spawn_blocking work normally continues after its async caller is dropped can make the disk side effect outlive the code that would have committed or rolled back its in-memory state.

**Recommendation for Claude Code:**

1. Model journal transitions explicitly, not as “mutate memory, await write, then maybe roll back”. The durable representation should distinguish at least a prepared record (request not yet dispatched) from an in-flight/uncertain record (request may have been dispatched).
2. Make journal mutations owned by a cancellation-independent worker/actor or another mechanism that completes each transition even if the delivery task is dropped. A dropped caller must not silently abandon a half-completed transition.
3. For out, persist the prepared state first; advance to the uncertain/dispatched state at the narrowest possible boundary immediately before the network operation. Recovery may safely retry a prepared record, while an uncertain record must follow the configured unconfirmed policy.
4. For back(false), do not consider the in-memory removal complete until the durable removal has completed. If the caller disappears, an independent journal worker must finish the cleanup or preserve an explicit recoverable state.
5. Keep the existing “write journal before network send” safety property. Do not solve cancellation by simply sending before journaling, because that reopens the crash window that SendJournal was introduced to close.
6. Preserve atomic file replacement and ordered writes, and ensure the writer's queue/worker is drained during graceful shutdown before the scheduler aborts channel tasks. A timeout must not turn a known-unsent operation into an apparently uncertain one without an explicit state transition.
7. Add deterministic tests using a controllable writer/barrier: cancel begin after insertion but before write completion; cancel back(false) while waiting for the writer lock; cancel during the disk rewrite; abort a channel task during shutdown grace; then reconstruct a fresh Journal and verify that never-dispatched / definitely-unsent posts are not settled as sent.
8. Test both RetryUnconfirmed settings and both ordinary single-entry and multi-entry digest notes. Assert the resulting cache.json history, not only the in-memory journal map.
9. Document the unavoidable ambiguity boundary: once a request may have been handed to the network stack, recovery cannot infer remote receipt from a missing response. The fix must reduce the uncertain state to that real boundary rather than broaden it to local journal I/O.

**Validation status:** static source review only. No tests, builds, runtime cancellation injection, disk fault injection, live requests or delivery targets were exercised. The source establishes the await/mutation order and the recovery interpretation; the scenarios are derived from those paths and Tokio's documented cancellation behavior, not runtime reproductions.

**Implementation references:**

- src/in_flight.rs:75-105: journal snapshot/write and begin mutation/rollback.
- src/in_flight.rs:108-118: end(false) removes in memory before awaiting durable rewrite.
- src/in_flight.rs:163-191: Note::out, back and recorded.
- src/http.rs:1695-1715: journal note is written before request.send().
- src/app.rs:2437-2445: ordinary delivery and note.back() call.
- src/app.rs:3878-3889: shutdown grace, cancellation, timeout and abort_all.
- src/app.rs:778-833: leftover records become sent history by default unless retry-unconfirmed is enabled.

**External references:**

- [Tokio select! cancellation safety](https://docs.rs/tokio/latest/tokio/macro.select.html#cancellation-safety) — cancellation is dropping an unfinished future; cancellation safety depends on that future's behavior.
- [Tokio task module](https://docs.rs/tokio/latest/tokio/task/index.html) — spawned blocking work cannot be aborted once it has started.
- [Tokio Mutex](https://docs.rs/tokio/latest/tokio/sync/struct.Mutex.html) — FIFO acquisition describes lock ordering, not transactional rollback of caller-side mutations.


## 32. FEEDSTORE-001 follow-up: a late stale response can regress the shared feed snapshot

### FEEDSTORE-002 — concurrent channel fetches are not coalesced and commit in completion order (P2)

**Relationship to existing finding:** This is a distinct consequence of the same missing cross-channel per-URL coordination described in FEEDSTORE-001. FEEDSTORE-001 documented the split-lock race that can pair one response's validators with another response's entries. This follow-up documents a simpler stale-writer interleaving: a valid but older response completes after a newer response and replaces the newer snapshot. It should be fixed as part of the same per-URL transaction/generation work, not treated as an unrelated storage subsystem.

**Severity:** P2 · **Confidence:** source-confirmed concurrency topology, completed-read cache semantics, unconditional stale snapshot replacement and commit ordering. The timing scenario was not runtime reproduced.

**Source evidence:**

1. The scheduler supports more than one channel task at a time: run_queue starts a channel task while running.len() is below MaxConcurrentChannels (clamped to 1–8). run_once has the same bounded concurrent-channel behavior.
2. App::check constructs Sites::of(&channel.feeds) inside each individual channel run. Sites therefore serializes same-site feeds only within that one channel; two separate channels have separate Sites maps and do not share a per-URL lock.
3. For a URL present in several channels, App::check asks Reads::fresh before entering the async fetch future. Reads::fresh only returns an already-completed Read from the shared HashMap. There is no in-progress reservation, single-flight future, or second freshness check after a channel starts waiting/fetching.
4. If neither channel has yet called App::share, both can observe no fresh Read and both proceed to Pipeline::fetch. The later App::share call stores whichever result completes at that point; Reads::note unconditionally inserts the new Read and does not compare a response generation or source-fetch start order.
5. The timestamp passed to App::share is fetched_at, captured after the fetch future completes. Consequently, a response that started earlier but completed later can receive a later cache timestamp than a newer response that completed first.
6. Pipeline::save calls StateStore::set_feed_snapshot for a successful 200. StateStore updates body_keys and then calls FeedStore::put. FeedStore::put replaces entries whenever the current list differs from the incoming list; it has no response generation or monotonic freshness check that rejects a late response.
7. StateStore::set_feed_snapshot does preserve the maximum NEWEST publication timestamp, but that does not prevent the item list, validators and body key from being replaced by the late response. A high-water publication date is not a commit-order guard for the snapshot itself.
8. A later channel can consume the most recent shared Read through Pipeline::read_before, which replays the currently saved entries without making a new request. Because the late stale response is inserted with a completion-time timestamp, that stale snapshot can be considered fresh for the configured sharing window.

**Concrete interleaving:**

- Two enabled channels contain the same feed URL and are checked concurrently because MaxConcurrentChannels is greater than one.
- Both evaluate Reads::fresh before either has published a completed Read, so both start independent HTTP requests.
- Request A starts first and receives older feed body A, but its response is slow.
- Request B starts later, receives newer body B, completes first, and saves B's entries, body key and validators. Its channel processes the new item(s).
- Request A then completes with the older body A. Its Pipeline::save call sees that A differs from the currently stored B and replaces the saved entries and associated metadata with A. The later completion time is also written into Reads by App::share.
- The second channel (or another channel that follows the same URL) now sees A as a fresh completed shared read and Pipeline::read_before replays the saved A entries instead of fetching B again.
- If an item that appeared only in B disappears from the upstream feed before the next independent fetch, a channel that never processed B may never see that item. This is a conditional loss window; it requires overlapping checks, out-of-order completion with different bodies, and an item that does not remain available for a later fetch.

This scenario is different from the FEEDSTORE-001 validator/body mismatch: here the late response can overwrite the entire snapshot coherently with its own older response. The problem is that “last writer to finish” is not necessarily “newest upstream representation”.

**Impact:**

- Shared feed reuse can temporarily distribute stale entries after a newer response has already been fetched.
- A late older response can roll back the saved feed list, body key and conditional validators to an earlier representation.
- A channel that relies on shared replay may miss a newly published item during the sharing window. If that item is removed upstream before the channel fetches independently, its notification may be missed for that channel.
- Duplicate requests also defeat part of ShareFeeds' purpose and can increase provider traffic or rate-limit pressure, but the stale snapshot regression is the more important consequence.

**Recommendation:**

1. Add a process-wide per-normalized-feed single-flight coordinator. A channel should await an existing in-progress fetch rather than starting another one when the same URL is already being fetched.
2. Do not rely on single-flight alone: retain a per-feed generation or compare-and-commit token so an older response cannot replace a newer snapshot even if another code path, forced refresh or future feature bypasses the coordinator.
3. Assign the generation when a fetch is initiated, and only publish entries, body key, ETag, Last-Modified, found-feed metadata and shared-read metadata if the result still owns the newest accepted generation.
4. Make Reads::fresh and the in-flight reservation one coordinated operation (or use an actor); a separate “check cache, then fetch” sequence is a classic check-then-act race.
5. Ensure App::share cannot publish a stale completion as the freshest read. Store a generation or monotonically ordered request token in Read and reject older completions.
6. Preserve forced refresh semantics: an explicit user request may need to bypass an existing cache entry, but it should not allow an older in-progress request to overwrite the forced refresh's result.
7. Add deterministic tests with barriers: two channels start the same URL; B (new body) completes and commits first; A (old body) completes second; assert A cannot replace B's entries, body key, validators or shared Read. Then verify a third channel reuses B and sees its new item.
8. Add a test where the new item is removed from the next upstream response, and assert that every channel which was supposed to share the newer result has already received it or has a recoverable pending item.
9. Add a separate assertion that two channels with the same URL issue only one network fetch when ShareFeeds is enabled and no completed Read exists, while ShareFeeds: false preserves independent reads.

**Validation status:** static source review only. No concurrent channel tasks, network requests, response ordering, disk writes or delivery targets were exercised. The source establishes that concurrent same-URL requests are possible and that snapshot/read publication is completion-ordered; the constructed interleaving is not a runtime reproduction.

**Implementation references:**

- src/app.rs:2897-2972: shared-read freshness is checked before the fetch; per-channel Sites lock is acquired only inside the fetch future.
- src/app.rs:2979-2985: outcomes are shared after fetch completion.
- src/app.rs:912-947: App::share unconditionally publishes the completed Read and wakes other channels.
- src/app.rs:3792-3825: scheduler permits multiple concurrently running channel tasks.
- src/config.rs:709-725: MaxConcurrentChannels is configurable; validation permits 1–8.
- src/shared.rs:56-90: Reads::fresh and Reads::note; no in-flight state or generation comparison.
- src/feed.rs:1622-1718: successful feed save and snapshot publication.
- src/state.rs:1166-1215: body key and feed snapshot updates.
- src/feed_store.rs:464-490: split check/prepare/commit and unconditional replacement when incoming entries differ.

**External references:**

- [Tokio shared state guidance](https://tokio.rs/tokio/tutorial/shared-state) — shared mutable state needs explicit coordination; a mutex protecting a map does not make a multi-step check-then-act workflow atomic.


## 33. HTTP response-size and scheduler-concurrency limits do not compose into a memory budget

### RESOURCE-001 — individually bounded downloads can exhaust memory in aggregate (P2)

**Severity:** P2 · **Confidence:** source-confirmed per-response cap, independent concurrency controls and maximum scheduler fan-out. The aggregate peak is a calculated upper bound, not a measured resident-set result; no stress test was run.

**Affected path:** config validation → App::run_queue / App::check → Ahead::new → Net::acquire → http::read_body → feed parsing and snapshot processing.

**Source evidence:**

1. NetworkConfig defaults maxResponseBytes to 16 MiB and accepts a configured value up to 268,435,456 bytes (256 MiB). The code comment explicitly notes that a 0.25 MiB compressed answer can expand to 256 MiB after HTTP decompression.
2. NetworkConfig accepts maxConcurrentRequests from 1 through 10,000. When it is absent, http_concurrency() returns None unless NetworkFriendlyMode is enabled; Net::configure then creates no HTTP semaphore. NetworkFriendlyMode defaults false.
3. The application scheduler independently allows MaxConcurrentChannels from 1 through 8. When OvertakeSlow is enabled (the default), run_queue may keep up to three additional slow channel tasks alongside that configured limit.
4. Each channel's Ahead scheduler can have up to MaxConcurrentFeeds active reads. The setting is validated from 1 through 16; the default is 4. Ahead::advance counts active Reading futures against at_once. The additional 2 * at_once slots are for already-completed results waiting to be handed over, not additional active network reads.
5. These limits compose multiplicatively: with MaxConcurrentChannels=8, OvertakeSlow enabled, MaxConcurrentFeeds=16 and no lower maxConcurrentRequests semaphore, the scheduler can have up to 11 channel tasks × 16 active feed reads = 176 concurrent feed fetches. The 10,000-request setting, if explicitly chosen, does not reduce this application-level maximum.
6. Net::acquire obtains the optional semaphore permit before the request. The permit remains in scope through response-body reading. This is useful when configured, but the absence of a semaphore means no independent global network/memory ceiling.
7. read_body incrementally appends response chunks to a Vec until maxResponseBytes is exceeded. It then decodes the complete Vec into a String. The per-response byte ceiling is therefore not an aggregate process-memory budget, and later feed parsing / DOM / JSON / entry materialization can add further allocations.
8. The scheduler's per-channel Sites mutex serializes feeds by the source-site key only within that channel. It does not impose a global memory budget across different hosts or different channel runs.

**Calculated exposure (not a benchmark):**

| Configuration | Maximum active fetches from scheduler | Response cap | Aggregate response bytes if every active fetch reaches cap |
|---|---:|---:|---:|
| Defaults: 1 channel × 4 feeds, no OvertakeSlow expansion | 4 | 16 MiB | 64 MiB |
| Maximum scheduler fan-out: 11 channels × 16 feeds | 176 | 16 MiB | 2,816 MiB (2.75 GiB) |
| Maximum scheduler fan-out and maximum response cap | 176 | 256 MiB | 45,056 MiB (44 GiB) |

These figures count only the response-body byte buffers. They exclude String conversion, parsed feed/HTML/JSON structures, extracted entries, per-request metadata, TLS/network buffers, browser workers and other application state. They are not claims that the process will necessarily allocate the entire theoretical amount: all responses must be concurrently near their configured caps. They show that the validated individual limits do not guarantee a safe combined memory ceiling.

**Impact:**

- A high-throughput configuration can exhaust RAM even though every individual HTTP response obeys maxResponseBytes and every scheduler setting passes validation.
- A remote feed host can contribute to the pressure simply by returning large but individually permitted bodies; an attacker does not need to exploit an unbounded response.
- Under memory pressure, the process may be OOM-killed or become unresponsive while parsing and persisting feed results. This can interrupt unrelated channels and delay or prevent delivery.
- A configured maxConcurrentRequests value up to 10,000 can give a misleading impression that it is the controlling concurrency ceiling. The effective active-fetch count is currently determined by the scheduler's channel/feed product unless the network semaphore is set lower.
- This is distinct from PARSE-001 / XML-001 / PARSE-002: those findings concern memory amplification after an individual body has been accepted. RESOURCE-001 concerns the simultaneous aggregate of many individually bounded response bodies before and during parsing.

**Recommendation for Claude Code:**

1. Introduce a process-wide memory-oriented budget for response buffering, not just a request-count semaphore. Reserve weighted permits based on a conservative per-request allowance before reading the body, and release them only after the body and its parse pipeline no longer retain the large allocations.
2. If exact Content-Length is known, reserve against it but clamp to the global budget; if unknown or compressed, grow the reservation as decoded chunks arrive. Do not trust Content-Length as the sole bound.
3. Treat decompressed bytes as the charged quantity. Reqwest's response chunks are the bytes that read_body appends, so the budget must track those bytes rather than the compressed wire length.
4. Set a conservative global default for maxConcurrentRequests or derive it from available memory and maxResponseBytes. Do not allow the default “no semaphore” path to combine with high scheduler fan-out without an explicit memory policy.
5. Validate or warn on the product of MaxConcurrentChannels, OvertakeSlow's extra channel allowance, MaxConcurrentFeeds and maxResponseBytes. A warning is useful for configuration feedback, but a runtime budget is still required because actual response sizes and parser amplification vary.
6. Consider a separate parser-work/memory budget that remains held after the HTTP body is downloaded; releasing the HTTP permit immediately after read_body would still allow many large decoded documents to be parsed simultaneously.
7. Preserve per-host serialization and the ability to overtake slow feeds, but do not use those scheduling features as a substitute for a process-wide resource budget.
8. Add deterministic resource tests with a local synthetic server and barriers: many concurrent bodies just below the cap; unknown Content-Length; compressed responses whose decoded size approaches the cap; a mixture of large and small feeds; OvertakeSlow with maximum channel/feed settings; and a global budget that blocks new body growth until memory reservations are released. Measure peak RSS in a separate benchmark profile, not as a timing-sensitive unit-test assertion.
9. Expose useful diagnostics: active body bytes, reserved body bytes, active parse bytes or parse slots, waiters for the memory budget, rejected responses and high-water marks. Keep metric cardinality bounded; do not label each unique feed URL as a separate series.

**Validation status:** static source review and arithmetic only. No configuration was loaded, no HTTP server was started, no synthetic responses were downloaded, no RSS/heap measurements were taken, and no tests/build/runtime commands were run. The maximum concurrent fetch count is derived from validated scheduler limits and the Ahead implementation; aggregate byte figures are theoretical cap products, not observed allocations.

**Implementation references:**

- src/config.rs:160-174: NetworkConfig defaults and optional HTTP concurrency.
- src/config.rs:294-339: NetworkFriendlyMode, maxConcurrentRequests, request deadline and maxResponseBytes validation/defaults.
- src/config.rs:740-750: MaxConcurrentChannels 1–8 and MaxConcurrentFeeds 1–16 validation.
- src/app.rs:3557-3579: OvertakeSlow allows three extra slow channel tasks.
- src/app.rs:3792-3805: scheduler's concurrent channel limit and start logic.
- src/app.rs:2979-2990: Ahead is constructed using MaxConcurrentFeeds.
- src/ahead.rs:33-75: active-reading and queued-completion slot limits.
- src/http.rs:465-467: optional semaphore construction.
- src/http.rs:469-480: semaphore is absent when configured concurrency is None.
- src/http.rs:1199-1250: response Vec growth, decoded-body conversion and response cap.
- src/http.rs:667-706: optional HTTP semaphore acquisition and active-request accounting.
- src/http.rs:1119-1127: the HTTP permit is acquired before the request and remains in scope through read_body.

**External references:**

- [Tokio Semaphore](https://docs.rs/tokio/latest/tokio/sync/struct.Semaphore.html) — a semaphore limits concurrent access only to the extent that all relevant work acquires permits; it does not itself impose a byte-weighted memory budget.
- [OWASP API4:2023 — Unrestricted Resource Consumption](https://api-security.owasp.org/editions/2023/en/0xa4-unrestricted-resource-consumption/) — resource controls need to cover memory, CPU, time and the multiplicative cost of batched or concurrent work.
