# Calendars

*[Polska wersja](calendars.pl.md)*

Matches, races, a league's schedule, concerts, meetings, days off, the end of support of a program:
thousands of sites keep such dates in a calendar that programs can read (an address that ends in
`.ics`, or begins with `webcal://`). Put the address in `RSS`, and every event is a post right when it
begins:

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
> 🗓️ **When** · February 5, 2027 20:30 (in an hour) – 22:15
> 👤 Ekstraklasa

Everybody sees the times in his own zone. In the dashboard the address goes into **Add a site**, which
shows the next three events and asks when the post should come. `xfeeder preview ADDRESS` lists them too.

## When the post comes

What stands after the `#` of the address says it:

| Address | The post comes |
| --- | --- |
| `…/league.ics` | when the event begins |
| `…/league.ics#before=1h` | an hour before. Also `30m`, `1d`, `1w`, up to 60 days |
| `…/league.ics#before=1d,1h,0` | three times: a day before, an hour before, and when it begins |
| `…/holidays.ics#at=07:30` | events that last whole days have no hour: their post comes at half past seven. Without it at 08:00 |
| `…/holidays.ics#before=1d&at=18:00` | at six in the evening of the day before |
| `…/meetups.ics#new` | when somebody puts an event into the calendar, or calls one off |

The worker does not wait for its next check: it looks at the calendar when the next post is due, a second
after the time, and otherwise as often as at any feed (`TimeChecker`). An event that was moved is posted at
its new time, one that was called off is not. When XFeeder was off at the time, the post comes as soon as
it runs again, unless the event is over, or began more than twelve hours ago.

Of a series ("every other Tuesday") each event is a post; with `#new` the series is one. Filters, mentions,
a digest (`DigestAt`) and everything else of a channel work as with any feed: to hear of one club only, take
the league and `"Filters": { "Include": ["Legia"] }`.

## Where to find the address

- **Google Calendar**: the address of a public calendar's page is enough (`calendar.google.com/calendar/embed?src=…`
  or the link of the button "Share"). Of your own one: Settings → the calendar → "Secret address in iCal format".
- **Outlook**: Settings → Shared calendars → Publish a calendar. Both links work, `.html` and `.ics`.
- **iCloud**: share the calendar as a public one; the link begins with `webcal://`.
- **Meetup**: `https://www.meetup.com/NAME-OF-THE-GROUP/events/ical/`
- **Sites on WordPress with The Events Calendar**: the address of the list of events and `?ical=1`.
- Elsewhere look for "Subscribe", "Add to calendar", "iCal" or "webcal".

A secret address opens your calendar for everybody who has it. XFeeder puts it into no post and no message to
another program; do not put it where others can read it either, such as a public repository with your
`config.json`.

Tried on 2027-01-01: schedules of leagues and clubs, Formula 1 and MotoGP (`fixtur.es`), League of Legends
(`zlypher.github.io/lol-events`), phases of the moon and meteors (`cantonbecker.com`), Python's releases, the end
of support of programs (`endoflife.date/calendar/ubuntu.ics`), talks of FOSDEM, events of the CCC, days off of
Poland and the United Kingdom, meetings of the Rust project.

## What is read

- The name, the beginning and end or how long it lasts, the place, the text, the link, a picture, the
  categories (for `Filters` and the tags of a forum), who organises it, or else the calendar's name.
- Series by days, weeks, months and years with all their rules but "in week 20", days that are left out or moved
  one by one. Of a series by the hour only the first event is posted.
- Times in any zone: by its name, by the rules in the file, by the names that Windows has for them. A time
  without a zone is one of the calendar's zone (`X-WR-TIMEZONE`), or of the computer that XFeeder runs on.
- A line that nearly all events of a calendar have ("Calendar not up to date? …") is left out of the posts, but
  not the link of a meeting. `Settings.TidyPosts: false` keeps it.
