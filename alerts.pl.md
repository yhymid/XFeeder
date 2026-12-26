# Powiadomienia: słowo w dowolnym z twoich feedów

[← Spis](README.pl.md) · [English](alerts.md)

Niektóre rzeczy nie mają własnego feedu: gra, o której piszą wszyscy, dziura w programie, którego używasz, serwery
MMO, które się zamykają, darmowe gry z Amazon Prime. Feedy, które śledzisz, i tak o nich piszą. Od Bety 278a5ca
(26 grudnia 2026) jeden kanał może zaglądać przez ramię wszystkim pozostałym:

```json
"Powiadomienia": {
  "Webhook": "${DISCORD_WEBHOOK}",
  "RSS": ["xfeeder://channels"],
  "Filters": { "Include": ["steam deck", "/\\bgta ?(6|vi)\\b/"], "ShowMatch": true }
}
```

`xfeeder://channels` to feedy wszystkich twoich pozostałych kanałów, `xfeeder://channel/Okazje` to feedy kanału
`Okazje`. Żadna strona nie jest o to pytana drugi raz: ten kanał bierze to, co przeczytały inne, w kilka sekund od
chwili, gdy jest coś nowego. Pierwsze sprawdzenie nic nie wysyła. Z `ShowMatch` post zaczyna się od słów wokół
tego znalezionego, jeśli nie ma go w tytule: „🔎 Działa z laptopami, **Steam Deckiem**, ROG Ally”.

## Sprawdzone na tym, co strony naprawdę napisały

Policzone filtrem XFeedera **26 grudnia 2026** na 19 451 wpisach, które działający worker miał zapisane z około
1000 feedów: tyle, ile każdy feed ma na liście, czyli dzień z ruchliwej strony i lata z cichej. „Ostatni tydzień”
to posty, które taki kanał wysłałby od 19 do 26 grudnia.

| Co | `Filters` | Znalezione | Ostatni tydzień |
|---|---|---|---|
| Gra, o której piszą wszyscy | `{ "Include": ["/\\bgta ?(6\|vi)\\b/", "/grand theft auto (6\|vi)\\b/"] }` | 132 wpisy z 48 feedów | 58 |
| Urządzenie | `{ "Include": ["steam deck", "steamos"] }` | 170 z 29 | 105, głównie ogłoszenia (OLX): wymień tylko kanały z wiadomościami |
| Dziury w tym, czego używasz | `{ "Include": [{ "title": "/steam\|discord\|linux\|debian\|ubuntu\|arch\|kde\|openssh\|sudo\|firefox\|chrome/", "contentSnippet": "/cve-\|vulnerab\|podatno\|exploit\|backdoor/" }] }` | 20 z 14 | 9: pięć stron o backdoorze w pakiecie anacron w Debianie, pierwsza 25 grudnia o 05:46 UTC |
| Gry, których serwery się zamykają | `{ "Include": [{ "title": "/shut(ting\|s)? down\|shutdown\|end of service\|wyłącz\\w* serwer/", "contentSnippet": "/\\bgames?\\b\|mmo\|studio/" }] }` | 4 z 4 | 2: Aion w Ameryce Północnej, mobilne Destiny |
| Rust jako język, nie gra | `{ "Include": [{ "title": "/\\brust\\b/" }], "Exclude": ["facepunch", "/\\bwipe\\b/"] }` | 192 z 42 | 25 |
| Granie na Linuksie | `{ "Include": [{ "title": "/\\b(proton\|dxvk\|vkd3d\|gamescope\|mangohud\|lutris\|heroic)\\b/" }], "Exclude": ["proton services", "protonmail", "proton vpn"] }` | 13 z 9 | 3 |
| Słowa, które same są dość rzadkie | `{ "Include": ["cachyos", "hyprland"] }` | 70 z 10 | 4 |
| Darmowe gry z Amazon Prime (Luna), które nie mają feedu | `{ "Include": ["prime gaming", "amazon luna"] }` | – | jeden 25 grudnia (ppe.pl); lista na miesiąc przychodzi w jego pierwszych dniach |

## Co zrobić, żeby trafiało

- **Własna nazwa** („cachyos”) niczego więcej nie potrzebuje. Zwykłe słowo potrzebuje drugiego pola: obiekt
  pasuje, gdy pasują wszystkie jego pola, więc „linux” w tytule i „backdoor” w tekście znajdują wiadomości, a
  każde z osobna setki innych rzeczy.
- **Szukaj w tytule**, gdy słowo może się w tekście pojawić przy okazji. Z 20 trafień na nazwy kart graficznych
  dziesięć to filmy, których opis kończy się linkami do sklepów.
- **Ceny**: przy `"MaxPrice"` wymień kanał z okazjami, nie wszystkie. `"RSS": ["xfeeder://channel/Okazje"],
  "Filters": { "Include": ["/rx ?9060 ?xt/"], "MaxPrice": 1500 }` wysyła kartę, gdy okazja podaje ją do 1500.
- **Jeden feed za głośny**: `"Feeds": { "olx.pl": { "Include": ["oled"] } }` wewnątrz `Filters` to dodatkowy filtr
  tylko dla tego feedu.
- **Najpierw wypróbuj**: `xfeeder preview --channel Powiadomienia --saved` mówi, ile z zapisanych przez XFeedera
  wpisów przechodzi, z ilu feedów i ile z ostatniego tygodnia, i wypisuje najnowsze ze znalezionymi słowami. Nikogo
  nie pyta. Tak powstała tabela powyżej.
- Wzmianka z dźwiękiem: `"Ping": "ID roli"` w kanale.
