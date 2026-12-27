# Date and time

A date or a time that the ADE shows is written by one function of
`wb-time.ts` ([ADR-0096](../adr/0096-one-crate-owns-the-timestamp-forms.md)
D8). The daemon sends an instant; the function shows it in the time zone of
the system the browser runs on.

Layer: element (atom). Made of: text.

## One way to write

- English, as the other text of the page.
- A 24-hour clock, with two digits for the hour: `09:02`.
- The month as a word: `5 Jan`, not `05/01`, which is also 1 May.
- The one exception is a time axis of a chart: `axisTimes` writes the format
  of the browser's language, as the operator decided on 2026-12-26. A browser
  in Portuguese shows `14:02:47`, one in American English `2:02:47 PM`.
- No zone name, because the zone is always the one of the reader.

## Which form to use

Choose by what the reader does with the time.

| The reader                                       | Function         | Example                                             |
| ------------------------------------------------ | ---------------- | --------------------------------------------------- |
| Reads a moment in a sentence or a status         | `momentTime`     | `14:02`, `4 Jan, 14:02`, `31 Dec 2025, 14:02`       |
| Waits for a moment, such as a limit reset        | `nextTime`       | `20:00`, `Tue 09:00`, `12 Jan, 09:00`               |
| Compares rows, or reads a property               | `fullTime`       | `15 Oct 2026, 19:48`                                |
| Needs the order or the proof: a log, a tooltip   | `exactTime`      | `15 Oct 2026, 19:48:07`                             |
| Needs only the day                               | `dayText`        | `15 Oct 2026`                                       |
| Reads a date that has no time, such as a release | `calendarDay`    | `6 Dec 2026`                                        |
| Has a code that expires in minutes               | `clockTime`      | `14:02`                                             |
| Reads the ticks of a chart                       | `axisTimes`      | `14:02:47`, `14:02`, `05/01` at midnight            |
| Finds a file by its name                         | `fileStamp`      | `2026-10-15-1948`                                   |
| Reads how long something has run                 | `runningTime`    | `8d 21h`, `2h 14m`, `5m`, `12s`                     |

- A list never uses `momentTime`: rows with different parts do not align.
- Use an age (`5m ago`) only when the age is the fact, such as "how old is
  this reading" or "how old is the last commit of a branch". An age is the
  same in each zone. It is written by `ageText` (`wb-attention.ts`).
- A new need gets a function in `wb-time.ts` and a row here first.
