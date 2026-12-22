# Zależności

[English](dependencies.md) · **Polski** · [Wszystkie notatki](README.pl.md)

Do linuksowego programu kompiluje się około 185 paczek (337 stoi w `Cargo.lock`, z innymi systemami
i częściami opcjonalnymi). Co to znaczy w 2026.

## Co się stało

- **20 sierpnia 2026, `arrayref`**: ktoś przejął konto właściciela. Wersja 0.3.10 dodała
  `proc-macro1`, o jedną cyfrę od paczki, którą mają wszyscy; jej skrypt budowania pobierał i
  uruchamiał program. Starsze wersje zostały wcześniej wycofane, więc sam Cargo wskazywał złą
  ([safedep](https://safedep.io/arrayref-proc-macro1-rust-build-time-malware/)). Wystarczyło
  skompilować.
- Skrypty budowania i makra proceduralne działają z wszystkimi Twoimi prawami. Co do piaskownicy jest
  zgoda, brakuje kogoś, kto ją zbuduje
  ([Build Security](https://internals.rust-lang.org/t/build-security/24166)).
- Prywatny rejestr sam z siebie nie pomaga: rozdaje to samo archiwum
  ([wątek](https://users.rust-lang.org/t/141994)).
- Paczki napisane przez model kompilują się i wyglądają na skończone; czy ktoś za nimi stoi, z
  zewnątrz nie widać ([Wild growth of crates](https://users.rust-lang.org/t/141432),
  [What is the sentiment of vibe coded crates?](https://users.rust-lang.org/t/138748)).

## Zasady tutaj

1. **Tydzień czekania.** Przejęte wydania zwykle wychodzą na jaw w kilka dni. Cargo 1.100 umie
   pominąć zbyt młode wersje (`global-min-publish-age` w
   [`.cargo/config.toml`](../../.cargo/config.toml)). Wyjątkiem jest ostrzeżenie dotyczące wersji,
   której używamy.
2. **`Cargo.lock` jest w repozytorium i wszędzie używamy `--locked`**, więc samo budowanie niczego
   nie zmienia.
3. **Ostrzeżenia sprawdza CI** ([`deny.toml`](../../deny.toml), cargo-deny): znane luki, wycofane
   wersje, źródła inne niż crates.io. Każdy wyjątek ma obok powód.
4. **Żadnej nowej paczki do czegoś, co zajmuje ekran kodu.** Najpierw zobacz, co już jest w drzewie i
   których cech nikt nie używa: usunięcie takich z axum i reqwest zabrało pięć paczek i przyczynę
   jednego ostrzeżenia.
5. Zanim coś dodasz: kto to publikuje, ile to ma lat, ilu od tego zależy, czy ma skrypt budowania,
   czy w repozytorium jest ten sam kod co w archiwum?

## Kompilator też jest zależnością

- 1.96.1, 1.97.1, 1.98.1 i 1.99.1 naprawiały każde błędny kod z wydania przed nimi. Na `.0` też można
  poczekać do `.1`.
- W musl dostarczanym przez rustup w wersji 1.95 naprawiono dwa CVE. Statyczny program nosi swoją
  bibliotekę C ze sobą: aktualizacją jest ponowne zbudowanie.
