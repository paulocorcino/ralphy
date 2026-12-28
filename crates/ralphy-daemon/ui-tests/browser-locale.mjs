// The language of the test's browser. `Intl` reads the language of the machine
// when no locale is named, so a test that shows a date would pass on one
// machine and fail on another: with this module the default is `en-GB`.
const System = Intl.DateTimeFormat;
let current = "en-GB";

Intl.DateTimeFormat = class extends System {
  constructor(locale, options) {
    super(locale ?? current, options);
  }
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
