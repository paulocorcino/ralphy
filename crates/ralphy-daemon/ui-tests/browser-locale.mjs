// The language of the test's browser. `Intl` reads the language of the machine
// when no locale is named, so a test that shows a date or a number would pass on
// one machine and fail on another: with this module the default is `en-GB`.
const Dates = Intl.DateTimeFormat;
const Numbers = Intl.NumberFormat;
let current = "en-GB";

Intl.DateTimeFormat = class extends Dates {
  constructor(locale, options) {
    super(locale ?? current, options);
  }
};

// `wb-number.ts` keeps its formatters, so one with no locale reads the language
// again each time it writes a number.
Intl.NumberFormat = function NumberFormat(locale, options) {
  if (locale !== undefined) return new Numbers(locale, options);
  return { format: (n) => new Numbers(current, options).format(n) };
};

/** Runs `fn` in a browser of the language `locale`. */
export function inLocale(locale, fn) {
  const before = current;
  current = locale;
  try {
    return fn();
  } finally {
    current = before;
  }
}
