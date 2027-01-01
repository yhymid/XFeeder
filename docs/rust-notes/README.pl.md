# Notatki o Ruście

[English](README.md) · **Polski**

To, do czego ludzie piszący usługi w Ruście doszli na własnych błędach, przeczytane w grudniu 2026
na [forum użytkowników Rusta](https://users.rust-lang.org),
[forum internals](https://internals.rust-lang.org), w blogach i opisach wydań, oraz co z tego
wynika dla XFeedera. Każda notatka podaje źródło i rozdziela dwie rzeczy: co mówi źródło, a co
zostało zmierzone tutaj. Liczby bez źródła są z XFeedera (patrz też
[changelog](../../CHANGELOG.md)).

| Notatka | O czym jest | Przeczytaj, zanim |
| --- | --- | --- |
| [Pamięć i alokatory](memory.pl.md) | Dlaczego proces jest większy niż jego sterta, co robi alokator musl, „wycieki”, które nimi nie są, zwarte postaci danych czytanych rzadko | zmienisz sposób trzymania wpisów albo historii lub spróbujesz innego alokatora |
| [Czas procesora](cpu.pl.md) | Szukanie pracy, której nie trzeba robić, profile, którym można ufać, haszowanie, wyrażenia regularne, parsowanie HTML; co dają LTO, profil (PGO) i inny alokator | zaczniesz cokolwiek optymalizować |
| [Async w Ruście z tokio](async.pl.md) | Anulowanie, `select!`, futurelock, kilka future w jednym zadaniu, kolejka za kimś wolnym, `Notify`, długie obliczenia, zatrzymywanie workera | napiszesz `select!`, limit czasu albo blokadę trzymaną przez `.await` |
| [Dostarczanie wiadomości](delivery.pl.md) | Dwa razy albo wcale: co zrobić, gdy nikt nie odpowiada; pliki atomowe, błędy dysku, limity; jak Discord układa post | ruszysz wysyłkę, historię, zamykanie albo wygląd postów |
| [Praca jako usługa](services.pl.md) | Protokół systemd bez biblioteki, bicie serca, które coś znaczy, Docker bez powłoki, blokady po zabiciu | ruszysz start, zamykanie albo pliki wdrożenia |
| [Program, który sam się podmienia](self-update.pl.md) | Gdzie jest własny plik, podmiana, dalej jako nowy program, droga powrotna, kompilacja na serwerze | ruszysz aktualizacje albo uruchomisz XFeedera z XFeedera |
| [HTTP i TLS](http-and-tls.pl.md) | Limity czasu, sesje, walidatory, limity, kultura | zmienisz klienta HTTP albo zaktualizujesz hyper, reqwest lub rustls |
| [Daty i tekst](dates-and-text.pl.md) | chrono, jiff i time; daty takie, jakie naprawdę piszą feedy; cięcie napisów; kodowania | dodasz format daty albo będziesz ciąć tekst |
| [Tekst artykułu](article-text.pl.md) | Jak znaleźć go na stronie, co serwis dokłada dookoła i po czym to poznać bez listy słów, teksty zawinięte albo zabezpieczone dwa razy | zmienisz to, co pokazuje post |
| [Dane wrogie i zepsute](hostile-input.pl.md) | Głębokość, rozmiar, panika, praca kwadratowa, feedy z błędami składni | napiszesz parser |
| [Zależności](dependencies.pl.md) | Sprawa `arrayref`, tydzień czekania, ostrzeżenia bezpieczeństwa, ocena paczki, poprawkowe wydania kompilatora | uruchomisz `cargo update` albo dodasz paczkę |
| [Testy i pomiary](testing.pl.md) | Dwie wersje obok siebie na prawdziwych danych, uszkodzone kopie prawdziwych feedów, odtwarzany internet, błędy dysku na żądanie | napiszesz, że nic się nie zmieniło |
| [Co dał nowy Rust](rust-releases.pl.md) | Od 1.89 do 1.100: co warto mieć i co blokuje najniższa wersja XFeedera (1.88) | podniesiesz najniższą wersję |
| [Feedy w 2026](feeds-2026.pl.md) | Co zmienia się w feedzie bez nowości, kiedy feedy publikują, co stało się z Redditem, YouTube i innymi, co robi dobry feed | dodasz źródło |
