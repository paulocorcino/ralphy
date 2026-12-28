# Numbers

A number that the ADE shows to a reader is written by one function of
`wb-number.ts`. The daemon sends the number; the function writes it.

Layer: element (atom). Made of: text.

## One way to write

- The format of the browser's language: its decimal mark and its groups of
  thousands. `Intl.NumberFormat` with no locale gives it. The page has no
  setting of its own for this. The examples below are of a browser in American
  English; one in Portuguese shows `155,9 GB` and `5.240`.
- Units stay as they are (`GB`, `k`, `%`), because the text of the page is in
  English.
- Some languages have no group in a number of four digits: Spanish writes
  `5240`. That is their rule, and the page keeps it.

## Which form to use

Choose by what the reader does with the number.

| The reader                                          | Function        | Example                    |
| --------------------------------------------------- | --------------- | -------------------------- |
| Counts things                                       | `count`         | `5,240`                    |
| Reads a measure that changes                        | `decimal`       | `12.0`                     |
| Reads a setting, or the ticks of a chart            | `plain`         | `0.5`, `2`                 |
| Reads the size of a file                            | `formatSize`    | `12.4 KB`, `940 bytes`     |
| Compares two files, or checks a size                | `formatBytes`   | `12.4 KB (12,698 bytes)`   |
| Needs only the exact size, such as in a tooltip     | `exactBytes`    | `12,698 bytes`             |
| Reads a size in a narrow cell or in a list          | `memorySize`    | `212 MB`, `1.2 GB`         |
| Compares an amount with its whole                   | `gigabytes`     | `6.0 of 16.0 GB`           |
| Reads a speed                                       | `rateParts`     | `22.8 MB/s`                |
| Reads an estimate in the bar of the editor          | `shortCount`    | `2.4k`, `150k`             |
| Reads a volume of tokens in the Spend tab           | `tokenCount`    | `8.4k`, `184.0k`           |
| Reads a part of a whole in the Spend tab            | `share`         | `38.2%`, `—`               |
| Reads a cost                                        | `money`         | `$2,350.59+`, `~$?`        |

- The three sizes are three rules. A file keeps one decimal, a cell that
  changes every few seconds keeps whole megabytes, and an amount and its whole
  keep one unit.
- A cost with no known price is `~$?`, never `$0`. A `+` says that the cost is a
  floor: some volume had no price.
- A count that can pass 999 goes through `count`. A whole percentage from 0 to
  100 can stay a template text.
- The lint rule `local-number-in-one-module` refuses `toFixed`,
  `toLocaleString` with a locale and `Intl.NumberFormat` in another module. It
  does not see a decimal in a template text, such as `${ms / 1000}`: use
  `plain`.
- A new need gets a function in `wb-number.ts` and a row here first.

## Not written here

- A CSS value, and a number that goes to the daemon: they keep the form of the
  machine.
- An issue number, a port, a version, a zoom, and a number input.
- A duration: it is in [Date and time](./date-time.md).
- The sentence of the daemon about a nearly full disk (`C: has 4.0 GB free
  (4 %)`). It also goes to Telegram and to other daemons, so it is one text in
  English.
