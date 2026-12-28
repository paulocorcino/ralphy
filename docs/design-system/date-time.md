# Date and time

A date or a time that the ADE shows is written by one function of
`wb-time.ts` ([ADR-0096](../adr/0096-one-crate-owns-the-timestamp-forms.md)
D8). The daemon sends an instant; the function shows it in the time zone of
the system the browser runs on.

Layer: element (atom). Made of: text.

## One way to write

- The format of the browser's language: its order of day and month, and its 12
  or 24 hours. `Intl.DateTimeFormat` with no locale gives it. The page has no
  setting of its own for this. The examples below are of a browser in British
  English or Portuguese; one in American English shows `10/15/2026, 7:48 PM`.
- The month as a number. A month name would be a word of another language in
  the English text of the page. The order is the one the reader knows.
- The weekday in English (`Tue 09:00`), as the text around it.
- No zone name, because the zone is always the one of the reader.

## Which form to use

Choose by what the reader does with the time.

| The reader                                       | Function           | Example                                      |
| ------------------------------------------------ | ------------------ | -------------------------------------------- |
| Reads a moment in a sentence or a status         | `momentTime`       | `14:02`, `04/01, 14:02`, `31/12/2025, 14:02` |
| Waits for a moment, such as a limit reset        | `nextTime`         | `20:00`, `Tue 09:00`, `12/01, 09:00`         |
| Compares rows, or reads a property               | `fullTime`         | `15/10/2026, 19:48`                          |
| Needs the order or the proof: a log, a tooltip   | `exactTime`        | `15/10/2026, 19:48:07`                       |
| Needs only the day                               | `dayText`          | `15/10/2026`                                 |
| Reads a date that has no time, such as a release | `calendarDay`      | `06/12/2026`                                 |
| Labels each column of a chart with its day       | `calendarDayShort` | `06/12`                                      |
| Has a code that expires in minutes               | `clockTime`        | `14:02`                                      |
| Reads the ticks of a chart                       | `axisTimes`        | `14:02:47`, `14:02`, `05/01` at midnight     |
| Finds a file by its name                         | `fileStamp`        | `2026-10-15-1948`                            |
| Reads how long something has run                 | `runningTime`      | `8d 21h`, `2h 14m`, `5m`, `12s`              |

- A list never uses `momentTime`: rows with different parts do not align.
- Use an age (`5m ago`) only when the age is the fact, such as "how old is
  this reading" or "how old is the last commit of a branch". An age is the
  same in each zone. It is written by `ageText` (`wb-attention.ts`).
- A new need gets a function in `wb-time.ts` and a row here first.
