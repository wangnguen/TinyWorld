/** The exact value `n / d`, with `d` above zero. Sums of decimals leave no noise: 0,1 + 0,2 - 0,3 is 0. */
export interface Fraction {
  n: bigint;
  d: bigint;
  /** From a root or a huge power, where only about 15 digits are right. */
  rough?: boolean;
}

/** Powers with more bits than this are worked out with ordinary numbers. */
const BITS_MAX = 8192n;
/** What is left of two rough numbers is noise when it is this much smaller. */
const NOISE = 10n ** 13n;

const size = (n: bigint) => (n < 0n ? -n : n);

const bits = (n: bigint) => size(n).toString(16).length * 4;

/** The value of "-12.5" or "1.5e-7". */
export function decimal(text: string): Fraction {
  const [digits = '', power = '0'] = text.split('e');
  const [whole = '', fraction = ''] = digits.split('.');
  const exponent = Number(power) - fraction.length;
  const [n, scale] = [BigInt(whole + fraction), 10n ** BigInt(Math.abs(exponent))];
  return exponent < 0 ? { n, d: scale } : { n: n * scale, d: 1n };
}

export function add(a: Fraction, b: Fraction): Fraction {
  const [left, right] = [a.n * b.d, b.n * a.d];
  const [n, rough] = [left + right, a.rough || b.rough];
  if (rough && size(n) * NOISE < size(left)) return { n: 0n, d: 1n, rough };
  return { n, d: a.d * b.d, rough };
}

export const negative = (a: Fraction): Fraction => ({ ...a, n: -a.n });

export const multiply = (a: Fraction, b: Fraction): Fraction => ({
  n: a.n * b.n,
  d: a.d * b.d,
  rough: a.rough || b.rough,
});

/** Null when `b` is zero. */
export function divide(a: Fraction, b: Fraction): Fraction | null {
  if (b.n === 0n) return null;
  return multiply(a, { ...b, n: b.n < 0n ? -b.d : b.d, d: size(b.n) });
}

/** Null when there is no such number or it is out of reach. */
export function power(base: Fraction, by: Fraction): Fraction | null {
  const times = by.n / by.d;
  if (times * by.d === by.n && size(times) * BigInt(Math.max(bits(base.n), bits(base.d))) <= BITS_MAX) {
    const count = size(times);
    const result = { ...base, n: base.n ** count, d: base.d ** count };
    return times < 0n ? divide({ n: 1n, d: 1n }, result) : result;
  }
  const [from, exponent] = [toNumber(base), toNumber(by)];
  const value = from === null || exponent === null ? NaN : from ** exponent;
  if (!Number.isFinite(value) || (value === 0 && base.n !== 0n)) return null;
  return { ...decimal(String(value)), rough: true };
}

/** The closest ordinary number, or null when it is too large or too small for one. */
export function toNumber({ n, d }: Fraction): number | null {
  // Numbers hold up to 1024 bits.
  const cut = BigInt(Math.max(0, bits(n) - 1000, bits(d) - 1000));
  const value = Number(n >> cut) / Number(d >> cut);
  return Number.isFinite(value) && (value !== 0 || n === 0n) ? value : null;
}
