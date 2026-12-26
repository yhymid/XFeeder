# HTTP i TLS

[English](http-and-tls.md) · **Polski** · [Wszystkie notatki](README.pl.md)

Jak przez cały dzień zadawać setkom serwerów to samo pytanie, szybko i grzecznie.

## Limity czasu

- Jeden limit na całe zapytanie jest albo za krótki dla dużego feedu, albo za długi dla martwego
  serwera. XFeeder ma osobny na nagłówki, osobny na ciszę w trakcie pobierania treści i jeden nad
  wszystkimi ponowieniami.
- Serwer może zamknąć połączenie z puli dokładnie wtedy, gdy zostaje wybrane. hyper 1.13 naprawił
  zapytanie, które czekało wtedy bez końca
  ([hyper#4202](https://github.com/hyperium/hyper/issues/4202)); zanim ktoś takie rzeczy znajdzie,
  kończy je limit na ciszę.
- `Retry-After` należy do harmonogramu, nie do czekania w środku zapytania.

## Połączenia i sesje

- Uzgodnienie TLS kosztuje więcej CPU niż przeczytanie małej odpowiedzi. rustls domyślnie pamięta
  sesje 32 serwerów; z feedami na 56 serwerach, pytanymi po kolei, 110 ze 112 połączeń zaczynało od
  pełnego uzgodnienia. Z miejscem na 256 nie było żadnego. Sesję wznawiają 43 z 54 prawdziwych
  serwerów.
- Pytanie o certyfikat klienta, które wraca na forum
  ([wątek](https://users.rust-lang.org/t/142512)), ma dla takiego klienta krótką odpowiedź: własnego
  certyfikatu nie potrzebuje, tylko korzeni do sprawdzenia serwera.

## Pytać mniej

- `ETag` i `Last-Modified` to najtańsze sprawdzenie, jakie istnieje, tam gdzie działają. Wiele
  serwerów datuje feed na nowo przy każdym zapytaniu, więc 200 to jeszcze nie nowość: patrz
  [Feedy w 2026](feeds-2026.pl.md).
- Pytaj tak często, jak często coś się pojawia, a po błędach wolniej. Feed, który leżał parę godzin,
  powinien zostać zauważony niedługo po powrocie: najpóźniej po ćwierci czasu awarii.
- Jedna odpowiedź dla wszystkich, którzy jej potrzebują. Jak stara może być, mówi każdy z nich, a nie
  pamięć podręczna: dwie minuty dla kanału, który wysyła od razu, połowa odstępu dla tego, który robi
  listę z dnia. A kto znajdzie coś nowego, mówi o tym reszcie. Dwanaście feedów w trzech kanałach: 61
  zapytań zamiast 183, a posty tak samo wcześnie.
- Kilku pytających w tej samej chwili to inny przypadek: pierwszy pyta, a reszta czeka na niego
  ([request coalescing](https://fasterthanli.me/articles/request-coalescing-in-async-rust)). Trudność
  jest wtedy, gdy ten pierwszy zostanie anulowany: reszta nie może czekać bez końca. `OnceCell`
  z `tokio` pozwala wtedy zacząć następnemu.
- User-Agent, który mówi, kto pyta i komu się poskarżyć. Feedy są pobierane tak, jak robi to każdy
  czytnik; strona, która chce mieć pewność, że to człowiek, zostaje w spokoju.

## Pod jaką nazwą

- User-Agent przeglądarki otwiera mniej drzwi niż własny. 290 stron z feedami, zapytanych
  23 grudnia 2026:

| Nazwa | Ile stron dało feed |
| --- | --- |
| `Chrome/120` (tak przedstawia się XFeeder) | 242 |
| `XFeeder/3.1 (+https://github.com/…)` | 252 |
| pierwsza, a po odmowie druga | 253 |

- Jedenaście stron, które odmawiają nazwie przeglądarki, widzi, że to nie ona (tak robi każdy blog na
  WordPress.com), albo uważa Chrome'a z 2023 roku za zbyt starego
  ([dlaczego](https://utcc.utoronto.ca/~cks/cspace-bad/cspace-old-browser.html)). Wikimedia prosi o
  uczciwą nazwę w swoich
  [zasadach](https://foundation.wikimedia.org/wiki/Policy:User-Agent_policy).
- Przejście po odmowie z nazwy przeglądarki na własną mówi o pytającym więcej, więc niczego nie
  ukrywa; w drugą stronę by ukrywało. Limitu (429) przestrzega się pod każdą nazwą.
- Jak wygląda odmowa: 403, 406, 520, gdy serwer za Cloudflare się rozłącza, i 202 ze stroną, gdy
  zapora chce najpierw obejrzeć gościa.

## Limity, które powinien mieć każdy klient

- Największy rozmiar liczony *po* rozpakowaniu i sprawdzany w trakcie czytania; `Content-Length` to
  tylko wskazówka dla pierwszej alokacji.
- Adresy znalezione w feedach prowadzą tylko do hostów publicznych, także po przekierowaniu i po
  rozwiązaniu nazwy: sprawdzaj adres, z którym się łączysz, a nie nazwę.
- Tokeny są w adresach (webhooki, Telegram): każda linia logu przechodzi przez jedną funkcję, która
  je usuwa.
