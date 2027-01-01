# Kalendarze

*[English version](calendars.md)*

Mecze, wyścigi, terminarz ligi, koncerty, spotkania, dni wolne, koniec wsparcia programu: tysiące stron
trzymają takie daty w kalendarzu, który umieją czytać programy (adres kończy się na `.ics` albo zaczyna od
`webcal://`). Wpisz ten adres w `RSS`, a każde wydarzenie będzie postem dokładnie wtedy, gdy się zaczyna:

```json
{
  "channels": {
    "Ekstraklasa": {
      "Webhook": "${DISCORD_WEBHOOK_1}",
      "RSS": ["https://ics.fixtur.es/v2/league/ekstraklasa.ics#before=1h"]
    }
  }
}
```

> 🔔 **Legia Warszawa - Korona Kielce**
> 🗓️ **Kiedy** · 5 lutego 2027 20:30 (za godzinę) – 22:15
> 👤 Ekstraklasa

Każdy widzi godziny w swojej strefie. W panelu adres wkleja się w **Dodaj stronę**: pokazuje trzy
najbliższe wydarzenia i pyta, kiedy ma przyjść post. To samo wypisuje `xfeeder preview ADRES`.

## Kiedy przychodzi post

Mówi o tym to, co stoi w adresie po `#`:

| Adres | Post przychodzi |
| --- | --- |
| `…/liga.ics` | gdy wydarzenie się zaczyna |
| `…/liga.ics#before=1h` | godzinę wcześniej. Też `30m`, `1d` (dzień), `1w` (tydzień), najwięcej 60 dni |
| `…/liga.ics#before=1d,1h,0` | trzy razy: dzień wcześniej, godzinę wcześniej i gdy się zaczyna |
| `…/wolne.ics#at=07:30` | wydarzenia na całe dni nie mają godziny: ich post przychodzi o wpół do ósmej. Bez tego o 08:00 |
| `…/wolne.ics#before=1d&at=18:00` | o szóstej wieczorem poprzedniego dnia |
| `…/spotkania.ics#new` | gdy ktoś doda wydarzenie do kalendarza albo któreś odwoła |

Worker nie czeka do następnego sprawdzenia: zagląda do kalendarza wtedy, gdy przychodzi pora na post,
sekundę po czasie, a poza tym tak często jak do każdego feeda (`TimeChecker`). Przeniesione wydarzenie jest
postem w nowym terminie, odwołane wcale. Jeśli XFeeder był wtedy wyłączony, post przychodzi, gdy znowu
działa, chyba że wydarzenie się skończyło albo zaczęło się ponad dwanaście godzin temu.

Z serii („co drugi wtorek”) postem jest każde spotkanie; przy `#new` cała seria to jeden post. Filtry,
wzmianki, podsumowanie (`DigestAt`) i wszystko inne w kanale działa jak przy każdym feedzie: żeby słyszeć
tylko o jednym klubie, weź ligę i `"Filters": { "Include": ["Legia"] }`.

## Skąd wziąć adres

- **Strona z wydarzeniami** często wystarczy: XFeeder sam znajduje kalendarz strony, która działa na The Events
  Calendar dla WordPressa, podaje link do swojego kalendarza (`webcal://`) albo ma w ramce kalendarz Google.
- **Kalendarz Google**: wystarczy adres strony publicznego kalendarza (`calendar.google.com/calendar/embed?src=…`
  albo link spod „Udostępnij”). Do własnego: Ustawienia → kalendarz → „Tajny adres w formacie iCal”.
- **Outlook**: Ustawienia → Udostępnione kalendarze → Publikuj kalendarz. Działają oba linki, `.html` i `.ics`.
- **iCloud**: udostępnij kalendarz jako publiczny; link zaczyna się od `webcal://`.
- **Meetup**: `https://www.meetup.com/NAZWA-GRUPY/events/ical/`
- Gdzie indziej szukaj „Subskrybuj”, „Dodaj do kalendarza”, „iCal” albo „webcal”.

Tajny adres otwiera Twój kalendarz każdemu, kto go ma. XFeeder nie wstawia go do żadnego posta ani
wiadomości dla innego programu; Ty też nie zostawiaj go tam, gdzie czytają inni, na przykład w publicznym
repozytorium z `config.json`.

Trzydzieści wypróbowanych adresów jest na stronie w [gałęzi `URL`](https://github.com/yhymid/XFeeder/blob/URL/calendars.pl.md):
ligi i kluby, Formuła 1, narty, UFC, League of Legends, starty rakiet, nocne niebo, dni wolne, wydania programów.
Kalendarzy Google nie dało się tam sprawdzić.

## Co jest czytane

- Nazwa, początek i koniec albo czas trwania, miejsce, opis, link, obrazek, kategorie (dla `Filters` i tagów
  forum), organizator, a gdy go nie ma, nazwa kalendarza.
- Serie co dni, tygodnie, miesiące i lata ze wszystkimi regułami poza „w 20. tygodniu”, z dniami pominiętymi
  albo przeniesionymi pojedynczo. Z serii co godzinę postem jest tylko pierwsze wydarzenie.
- Godziny w każdej strefie: po jej nazwie, po regułach z pliku, po nazwach, których używa Windows. Godzina bez
  strefy jest w strefie kalendarza (`X-WR-TIMEZONE`) albo komputera, na którym działa XFeeder.
- Linia, którą mają prawie wszystkie wydarzenia kalendarza („Calendar not up to date? …”), nie trafia do
  postów, ale link do spotkania tak. `Settings.TidyPosts: false` ją zostawia.
