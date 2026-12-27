import { fold, type Lang } from '@tinyworld/core';

import { add, decimal, divide, multiply, negative, power, toNumber, type Fraction } from './fraction';

/** Longer text is not something to work out. */
const TEXT_MAX = 120;
/** Beyond this many digits a result is written with a power of ten. */
const HUGE = 1e15;
const TINY = 1e-6;

export interface Answer {
  /** The result as it is shown and copied. */
  text: string;
  /** False for "2025-2026" or "30/4", which more often are years and dates than sums. */
  sure: boolean;
}

/** `15% * 230`, `(3 + 4) x 2`, `5 inch cm`, or null for any other text. */
export function calculate(text: string, lang: Lang): Answer | null {
  const typed = text.trim().replace(/\s*=$/, '');
  if (!/\d/.test(typed) || typed.length > TEXT_MAX || isDate(typed)) return null;
  const converted = convert(typed, lang);
  // "4 day week" is more often searched for.
  if (converted !== null) return { text: converted, sure: !/^\d+ (day|hour) week$/i.test(typed) };
  // "15 * 3 +" and "10 * 2." still show the result so far, so that the row stays while the rest is typed. A percent sign is no operator.
  const result = evaluate(typed.replace(/[-+*/x×·÷^(\s.,]+$/i, ''), lang);
  if (!result || result.steps === 0) return null;
  return { text: format(result.value, lang), sure: typed !== text.trim() || !isDoubtful(typed, result.value) };
}

/** 27/12/2026, 2026-12-27, 27/12/26. */
function isDate(text: string): boolean {
  if (/^(\d{4}([-/.])\d{1,2}\2\d{1,2}|\d{1,2}([-/.])\d{1,2}\3\d{4})$/.test(text)) return true;
  const [, first, second] = /^(\d{1,2})\/(\d{1,2})\/\d{2}$/.exec(text) ?? [];
  return first !== undefined && isDayAndMonth(Number(first), Number(second));
}

/** In either order. */
const isDayAndMonth = (a: number, b: number) => Math.min(a, b) >= 1 && Math.min(a, b) <= 12 && Math.max(a, b) <= 31;

const isYear = (n: number) => n >= 1900 && n < 2100;

/** Digits written together that can be something else than a sum: 2025-2026, 1900-1234, 555-123-4567, 30/4, 12/2026. */
function isDoubtful(text: string, value: number): boolean {
  if (/^\+?\d+(-\d+)+$/.test(text)) return value < 0 || /^1[89]00-/.test(text);
  const [, first, second] = /^(\d+)\/(\d+)$/.exec(text) ?? [];
  const [a, b] = [Number(first), Number(second)];
  const date = isDayAndMonth(a, b) || (isYear(a) && (isYear(b) || b <= 12)) || (isYear(b) && a <= 12);
  // "24/6" and "2000/4" come out even, so they are taken for sums.
  return date && !Number.isInteger(value);
}

// Numbers and expressions

/** The decimal mark. The other one separates thousands. */
type Mark = '.' | ',';

const NUMBER: Record<Mark, RegExp> = {
  '.': /^(\d+|[1-9]\d{0,2}(,\d{3})+)?(\.\d+)?$/,
  ',': /^(\d+|[1-9]\d{0,2}(\.\d{3})+)?(,\d+)?$/,
};

/**
 * The decimal mark of `numbers`, or null when they do not go together. What one of them tells holds for all: in
 * "1,250,000 + 10,000" the comma separates thousands. Where none tells, the language does: "1.250" is 1250 in Vietnamese.
 * There "35.000 * 1.5" has no answer, since 35 would be as wrong as 35,000 is likely.
 */
export function decimalMark(numbers: string[], lang: Lang): Mark | null {
  const marks: Mark[] = lang === 'vi' ? [',', '.'] : ['.', ','];
  const mark = marks.find((mark) => numbers.every((number) => NUMBER[mark].test(number)));
  const looksGrouped = (number: string) => /^[1-9]\d{0,2}[.,]\d{3}$/.test(number) && number.includes(mark!);
  return mark === undefined || (mark !== marks[0] && numbers.some(looksGrouped)) ? null : mark;
}

interface Value {
  value: Fraction;
  /** A bare percentage: "200 + 10%" adds 10% of 200. */
  percent: boolean;
}

const HUNDREDTH = decimal('0.01');

/** Works out `text`, or null when it is not an expression. `steps` counts the operators. */
function work(text: string, lang: Lang): { value: Fraction; steps: number } | null {
  const tokens = text.match(/\d[\d.,]*\d|[.,]?\d+|\*\*|\S/g) ?? [];
  const numbers = tokens.filter((token) => /\d/.test(token));
  const mark = decimalMark(numbers, lang);
  // Telephone numbers and codes begin with a zero.
  if (!mark || numbers.some((number) => /^0\d/.test(number))) return null;
  let at = 0;
  let steps = 0;
  let failed = false;
  /** `value`, or the end of the calculation when there is none. */
  const known = (value: Fraction | null, percent = false): Value => {
    failed ||= value === null;
    return { value: value ?? { n: 0n, d: 1n }, percent };
  };
  const take = (...marks: string[]): string | undefined => {
    const token = tokens[at]?.toLowerCase();
    if (token === undefined || !marks.includes(token)) return undefined;
    at++;
    return token;
  };

  const atom = (): Value => {
    if (take('(')) {
      const { value } = addition();
      // The last brackets can be left open.
      return known(take(')') || at >= tokens.length ? value : null);
    }
    const token = tokens[at] ?? '';
    if (!/\d/.test(token)) return known(null);
    at++;
    return known(decimal(token.replaceAll(mark === '.' ? ',' : '.', '').replace(mark, '.')));
  };
  const raised = (): Value => {
    let base = atom();
    while (!failed && take('%')) base = { value: multiply(base.value, HUNDREDTH), percent: true };
    if (failed || !take('^', '**')) return base;
    steps++;
    const by = signed().value;
    return failed ? base : known(power(base.value, by));
  };
  const signed = (): Value => {
    if (take('+')) return signed();
    if (!take('-', '−', '–')) return raised();
    const { value, percent } = signed();
    return { value: negative(value), percent };
  };
  const product = (): Value => {
    let left = signed();
    while (!failed) {
      const sign = take('*', 'x', '×', '·', '/', '÷');
      if (!sign) break;
      steps++;
      const { value } = signed();
      if (failed) break;
      left = known(sign === '/' || sign === '÷' ? divide(left.value, value) : multiply(left.value, value));
    }
    return left;
  };
  const addition = (): Value => {
    let left = product();
    while (!failed) {
      const sign = take('+', '-', '−', '–');
      if (!sign) break;
      steps++;
      const right = product();
      const part = right.percent && !left.percent ? multiply(left.value, right.value) : right.value;
      const value = add(left.value, sign === '+' ? part : negative(part));
      left = { value, percent: left.percent && right.percent };
    }
    return left;
  };

  const { value } = addition();
  return failed || at < tokens.length ? null : { value, steps };
}

function evaluate(text: string, lang: Lang): { value: number; steps: number } | null {
  const result = work(text, lang);
  const value = result && toNumber(result.value);
  return result && value !== null ? { value, steps: result.steps } : null;
}

// Units

type Kind = 'length' | 'mass' | 'volume' | 'area' | 'speed' | 'data' | 'time';

/** How many base units each unit is, and its names. Those with accents need them: "dam" is ten meters, "can" no unit. */
const UNITS: [Kind, number, string][] = [
  ['length', 0.001, 'mm'],
  ['length', 0.01, 'cm centimet'],
  ['length', 0.1, 'dm'],
  ['length', 1, 'm met meter meters metre metres'],
  ['length', 10, 'dam'],
  ['length', 1000, 'km kilomet kilometer kilometers'],
  ['length', 0.0254, 'in inch inches "'],
  ['length', 0.3048, "ft foot feet '"],
  ['length', 0.9144, 'yd yard yards'],
  ['length', 1609.344, 'mi mile miles dặm'],
  ['mass', 0.001, 'mg'],
  ['mass', 1, 'g gam gram grams'],
  ['mass', 100, 'lang'],
  ['mass', 1000, 'kg cân kilogram kilograms'],
  ['mass', 100_000, 'ta'],
  ['mass', 1_000_000, 'tan ton tons tonne tonnes'],
  ['mass', 453.59237, 'lb lbs pound pounds'],
  ['mass', 28.349523125, 'oz ounce ounces'],
  ['volume', 0.001, 'ml'],
  ['volume', 1, 'l lit liter liters litre litres'],
  ['volume', 1000, 'm3'],
  ['volume', 3.785411784, 'gal gallon gallons'],
  ['area', 0.0001, 'cm2'],
  ['area', 1, 'm2'],
  ['area', 10_000, 'ha hecta hectare hectares'],
  ['area', 1_000_000, 'km2'],
  ['area', 0.09290304, 'ft2 sqft'],
  ['area', 4046.8564224, 'acre acres'],
  ['speed', 1, 'km/h kmh kph'],
  ['speed', 3.6, 'm/s'],
  ['speed', 1.609344, 'mph'],
  ['data', 1, 'b byte bytes'],
  ['data', 1024, 'kb'],
  ['data', 1024 ** 2, 'mb'],
  ['data', 1024 ** 3, 'gb'],
  ['data', 1024 ** 4, 'tb'],
  ['time', 1, 's giay sec secs second seconds'],
  ['time', 60, 'min mins phut minute minutes'],
  ['time', 3600, 'h gio hour hours'],
  ['time', 86_400, 'ngay day days'],
  ['time', 604_800, 'tuan week weeks'],
];

/** Between the two units: "5 inch to cm", "5 inch ra cm", "5 inch = cm". */
const CONNECTORS = ['to', 'in', 'ra', 'sang', 'bang', 'thanh', '=', '->', '→', '='];

const unitKey = (unit: string) => fold(unit).replace('²', '2').replace('³', '3');

function unitOf(unit: string) {
  const named = (name: string) => UNITS.find(([, , names]) => names.split(' ').includes(name));
  return named(unit.toLowerCase().normalize('NFC')) ?? named(unitKey(unit));
}

const TEMPERATURES: Record<string, 'C' | 'F'> = { c: 'C', '°c': 'C', f: 'F', '°f': 'F' };

/** "5 inch cm", "1/2 mile to km", "37,5 c f". */
function convert(text: string, lang: Lang): string | null {
  // The number ends where the first unit begins.
  const [, amount = '', from = '', rest = ''] =
    /^([\d\s.,()+\-*/^]*\d\)?)\s*([^\d\s.,()+\-*/^]\S*)\s+(.+)$/.exec(text) ?? [];
  const words = rest.split(/\s+/);
  const to = words.at(-1)!;
  if (!from || words.length > 2 || (words.length === 2 && !CONNECTORS.includes(unitKey(words[0]!)))) return null;
  const amounts = work(amount, lang);
  // "60-70 kg" is a range.
  if (!amounts || (amounts.steps > 0 && amounts.value.n < 0n)) return null;
  const { value } = amounts;
  const show = (result: Fraction | null, unit: string) => {
    const shown = result && toNumber(result);
    return shown === null ? null : `${format(shown, lang)} ${unit}`;
  };
  const [cold, hot] = [TEMPERATURES[unitKey(from)], TEMPERATURES[unitKey(to)]];
  if (cold && hot && cold !== hot) {
    const result =
      cold === 'C'
        ? add(multiply(value, decimal('1.8')), decimal('32'))
        : divide(add(value, decimal('-32')), decimal('1.8'));
    return show(result, `°${hot}`);
  }
  const [source, target] = [unitOf(from), unitOf(to)];
  if (!source || !target || source[0] !== target[0] || source === target) return null;
  return show(divide(multiply(value, decimal(String(source[1]))), decimal(String(target[1]))), to);
}

// Results

/** At most this many digits of a result are trusted; the rest is noise of the calculation. */
const DIGITS = 13;

/** All decimals of a result that has few of them, otherwise enough to be useful: 0,3333 and 416.666,67. */
export function format(value: number, lang: Lang): string {
  const locale = lang === 'vi' ? 'vi-VN' : 'en-US';
  const size = Math.abs(value);
  if (size !== 0 && (size >= HUGE || size < TINY)) {
    const power = value
      .toExponential(5)
      .replace(/\.?0+e/, 'e')
      .replace('e+', 'e');
    return lang === 'vi' ? power.replace('.', ',') : power;
  }
  const whole = size < 1 ? 0 : Math.floor(Math.log10(size)) + 1;
  const show = (options: Intl.NumberFormatOptions) =>
    // No "-0".
    new Intl.NumberFormat(locale, { useGrouping: true, ...options }).format(value).replace(/^-(?=[0.,]*$)/, '');
  for (let decimals = 0; decimals <= Math.min(6, DIGITS - whole); decimals++) {
    if (Math.abs(Number(value.toFixed(decimals)) - value) <= size * 1e-14)
      return show({ maximumFractionDigits: decimals });
  }
  return size < 1 ? show({ maximumSignificantDigits: 4 }) : show({ maximumFractionDigits: size < 100 ? 4 : 2 });
}
