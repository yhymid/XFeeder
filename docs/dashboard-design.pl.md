# Dlaczego dashboard wygląda tak, a nie inaczej

[English](dashboard-design.md) · **Polski**

Dashboard zrobili ludzie od serwerów dla ludzi od serwerów. Formularz kanału miał 34 pola,
ustawienia 61, a droga do nowej strony to było pięć kroków i długie przewijanie. W grudniu 2026
dostał drugą twarz: dla kogoś, kto ma czternaście lat, serwer na Discordzie i telefon i chce, żeby
przychodziły tam nowości o jego grze. Tu jest napisane, na czym to stoi, żeby pozostało proste,
kiedy coś dojdzie.

## Co ludzie mówią o takich stronach

Przeczytane 26 grudnia 2026: 1500 komentarzy z Hacker News (Uptime Kuma, Home Assistant, ukryte
ustawienia, feedy na Discordzie), wyniki wyszukiwania z reddita, o botach do Discorda i o czarnych
ekranach oraz to, co badania mówią o nastolatkach.

**Lubią to, co działa po kilku minutach i mówi jedną rzecz.** Uptime Kumę chwalą ciągle tymi samymi
słowami: [łatwa w użyciu, świetny wygląd](https://news.ycombinator.com/item?id=37748923), gotowa w
dziesięć minut. Z dwóch botów do Discorda porównania polecają na początek tego, który ma mniej
opcji, a o drugim piszą, że ich nadmiar paraliżuje nowych właścicieli (piszą to konkurenci, więc z
przymrużeniem oka).

**Domownicy nie używają tego, czego trzeba szukać.** W jednej [opowieści o Home
Assistant](https://raspberrytips.com/family-smart-home-dashboard/) reszta domu uznała go za
przytłaczający, z za dużą liczbą podmenu, i nigdy nie zajrzała do ustawień. Jedna strona z
najważniejszym, przyciski do reszty i żadnych menu: teraz używają go codziennie, bez autora.

**Ukrywać ustawienia trzeba, ale nie w wielu miejscach.**

- [90% powinno być za jednym polem wyboru](https://news.ycombinator.com/item?id=32600092);
  przełącznik VLC między widokiem prostym a pełnym jest [„prawie
  idealny”](https://news.ycombinator.com/item?id=15355439).
- Nikt nie lubi [„Zaawansowane”, „Więcej”, „Wszystkie ustawienia” jedno za
  drugim](https://news.ycombinator.com/item?id=45619123) ani [ustawień w dwóch
  miejscach](https://news.ycombinator.com/item?id=30392213). Ktoś policzył w innym programie 20 sekcji
  „Zaawansowane” na dziewięciu stronach: nic nie mówi, w której jest to, czego szukasz, więc otwierasz
  każdą. Nielsen Norman Group widzi to samo: [więcej niż dwa
  poziomy](https://www.nngroup.com/alertbox/progressive-disclosure.html) są trudne w użyciu.
- Nie wolno chować tego, co potrzebne. W Syncthingu to [jedna
  opcja](https://news.ycombinator.com/item?id=27150314), której szukają wszyscy, i zdanie o tym, czy
  wszystko już wysłane.

**Strona, która pokazuje usterkę, powinna ją naprawiać.** Ktoś miał otwarte [trzy
panele](https://news.ycombinator.com/item?id=47648922), a i tak szedł naprawiać do konsoli.

**Dodawanie i usuwanie to sedno czytnika.** Ma być
[łatwe](https://news.ycombinator.com/item?id=31925634); najtrudniej jest [znaleźć
adres](https://news.ycombinator.com/item?id=7784281); a wielu
[odeszło](https://news.ycombinator.com/item?id=5381592), bo było tego za dużo.

**Nastolatki nie radzą sobie lepiej niż dorośli.** W pierwszym badaniu Nielsen Norman Group wykonały
55% zadań, a dorośli 66%. Czytają słabiej, decydują od razu i szybko rezygnują: [jeśli coś nie jest
od razu widoczne, odchodzą](https://mailman.yale.edu/pipermail/eas-info/2005/000578.html). Krótkie
teksty, nic, co miga, prosto, ale nie dziecinnie.

**Na komputerze strona z telefonu drażni.** Nielsen Norman Group [obserwowało 13
osób](https://www.nngroup.com/articles/content-dispersion/) przy stronach zrobionych najpierw na
telefon, oglądanych na komputerze: rozciągnięte utrudniały szukanie, wymagały przewijania i
pamiętania, co było wyżej; te same rzeczy obok siebie dało się porównać jednym spojrzeniem. [484
komentarze](https://news.ycombinator.com/item?id=38025767) pod tym badaniem mówią, co drażni
najbardziej: [ogromne przyciski, schowane menu i wąskie
kolumny](https://news.ycombinator.com/item?id=38026869), [cienki pasek pośrodku
pustki](https://news.ycombinator.com/item?id=38034153), [więcej
kliknięć](https://news.ycombinator.com/item?id=38030057) po to samo, [pomniejszanie do
80%](https://news.ycombinator.com/item?id=38026703) na małym laptopie i strony, które ktoś sprawdził
[tylko na ekranie 4K](https://news.ycombinator.com/item?id=38026875). Kiedy przechodzi się po liście i
zmienia to, co w niej jest, zwykła odpowiedź to lista po lewej i [wybrana rzecz po
prawej](https://www.patternfly.org/patterns/primary-detail/design-guidelines), jak w poczcie i w samym
Discordzie.

**Czerń jest chciana, biel na niej nie.** Ludzie proszą o prawdziwą czerń na ekranach AMOLED. Kto
próbował jej z czysto białym tekstem, ten się męczył: tekst świeci, najbardziej u wielu osób z
lekkim astygmatyzmem. Lekarstwem jest tekst trochę ciemniejszy i nie cienki, a nie szara strona.

## Co z tego wynika

1. **Co da się nacisnąć, ma kształt, reszta to tekst na czerni.** Nikt nie musi zgadywać i nie ma
   czego ozdabiać.
2. **Cztery miejsca**: Start, Kanały, Posty, Ustawienia; na telefonie pod kciukiem. **Jeden
   przełącznik** dodaje piąte, Developer, ze wszystkim, co dashboard miał wcześniej, bez zmian. Bez
   drugiego poziomu chowania i z jednym miejscem, w którym się szuka.
3. **Szeroki ekran pokazuje dwie strony naraz i nic nowego.** Te same słowa i ta sama kolejność; to,
   co na telefonie jest o jedno naciśnięcie dalej, stoi obok. Przy myszy rzeczy do naciskania mają
   44 piksele wysokości zamiast 52, a litery 16 zamiast 17. Kolumny zaczynają się od 1200 pikseli, więc
   ma je też laptop z 1280, a wiersze nie robią się dłuższe, niż wygodnie się czyta.
4. **Jedno zdanie mówi, jak jest**, a pod nim stoi to, co trzeba naprawić, z przyciskiem, który to
   robi. Tylko to, przy czym ktoś jest potrzebny: strony, która zniknęła na godzinę, tam nie ma.
5. **Jeden biały przycisk na stronie**, do tego, po co większość przyszła.
6. **Jedno pytanie na stronie** zamiast formularza, osiem dla kanału i siedem dla wszystkich.
7. **„Cofnij” zamiast „Czy na pewno?”** Kto się spieszy, najpierw naciska. Pyta tylko usuwanie
   kanału.
8. **Widać, że działa.** Nowa strona od razu wysyła najnowszy wpis; wcześniej nie przychodziło nic,
   dopóki strona czegoś nie napisała, i wyglądało to na zepsute. Od pustego folderu do pierwszego
   posta na Discordzie są cztery strony i żadnego pliku: podłącz, adres, kanał, włącz.
9. **Słowa czytelnika**: strona, a nie feed; „cisza nocna”, a nie `QuietHours`; „pod tym adresem nic
   nie ma”, a nie 404. W języku przeglądarki.
10. **#000, tekst #dedede, nagłówki #f2f2f2**, 17 pikseli, nic do naciskania poniżej 44. Zielone
   działa, żółte kogoś potrzebuje, czerwone stoi, a nic innego nie ma koloru.
11. **Lekko**: bez skryptów, czcionek i obrazków; cały wygląd to 16 KB CSS. Telefon nie dostaje
    tego, co pokazuje tylko szeroki ekran.

## W liczbach

Dziesięć kanałów z 48 stronami, na telefonie szerokim na 390 pikseli:

| | Wcześniej | Teraz |
|---|---|---|
| Pierwsza strona: słowa, ekrany | 385, 3,8 | 207, 2,0 |
| Kanały: słowa, ekrany | 287, 2,2 | 80, 1,2 |
| Jeden kanał: słowa | 348 | 118 |
| Pola po drodze do nowej strony | 34 | 1 |
| Ustawienia: pola, słowa | 61, 623 | 5 przełączników i wierszy, 49 |
| Pierwsza strona, kanały, ustawienia | 14, 11, 13 KB | 5, 7, 3 KB |
| Pierwsza strona, czas przygotowania | 45 ms | 9 ms |
| To samo przy 445 stronach | 249 ms | 42 ms |

## Kiedy coś dochodzi

Czy ktoś potrzebuje tego w pierwszym tygodniu? Wtedy zajmuje na tych stronach miejsce czegoś innego.
W przeciwnym razie idzie do pełnych ustawień. Strona nigdy nie dostaje drugiego białego przycisku, a
menu szóstego miejsca.
