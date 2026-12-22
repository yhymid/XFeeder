# Co dał nowy Rust

[English](rust-releases.md) · **Polski** · [Wszystkie notatki](README.pl.md)

XFeeder buduje się Rustem 1.88 lub nowszym, a wydania robi bieżąca wersja stabilna. Z
[opisów wydań](https://github.com/rust-lang/rust/blob/master/RELEASES.md) od 1.89 do 1.100 to, co ma
tu znaczenie.

## Przychodzi samo z nowszym kompilatorem

| Wersja | Co | Dla XFeedera |
| --- | --- | --- |
| 1.90 | linkowanie przez `lld` na `x86_64-unknown-linux-gnu` | szybsze budowanie testów |
| 1.93 | musl 1.2.5 zamiast 1.2.3 | statyczny program przy długich odpowiedziach DNS przechodzi na TCP |
| 1.95 | musl z poprawkami dwóch CVE | wystarczający powód, by zbudować statyczny program od nowa |
| 1.97 | nowe nazwy symboli (v0) | czytelne nazwy funkcji generycznych w profilach |
| 1.96.1, 1.97.1, 1.98.1, 1.99.1 | każda naprawia błędnie generowany kod | wydawać z `.1`, gdy już jest |
| 1.100 | Cargo pomija zbyt młode wersje | włączone, patrz [Zależności](dependencies.pl.md) |
| 1.100 | Cargo wykrywa nieużywane zależności | `[lints.cargo]`, warto uruchomić przed wydaniem |

## Wymagałoby podniesienia najniższej wersji

| Wersja | Co | Gdzie by pomogło |
| --- | --- | --- |
| 1.89 | `File::lock` | blokada na `cache.json`, dziś przez `libc` |
| 1.91 | `str::floor_char_boundary` | cięcie tekstów do limitu bajtów |
| 1.91 | `strict_add` i podobne | rachunki, które nie mogą się przekręcić, zapisane wprost w kodzie |
| 1.94 | `<[T]>::array_windows` | szukanie krótkich wzorców bajtów |
| 1.95 | warunki `if let` w `match` | długie `match` w parserach |
| 1.96 | `assert_matches!` | testy błędów |
| 1.98 | `String::from_utf16le` | feedy w UTF-16, dziś przez `encoding_rs` |
| 1.100 | `Allocator` dla `Vec` i `Box` | arena na każdy parsowany feed |
| 1.100 | `DropGuard` | sprzątanie pliku tymczasowego na każdej drodze wyjścia |

Żadna z tych rzeczy nie jest warta zamknięcia drzwi przed kimś, kto buduje kompilatorem ze stabilnej
dystrybucji. Z tego, co jest w 1.88, w użyciu są już: łańcuchy `let`, `LazyLock`, `is_none_or`,
domknięcia async.
