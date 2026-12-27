import { expect, test } from 'vitest';

import { calculate, decimalMark, format } from './calculator';

const vi = (text: string) => calculate(text, 'vi')?.text ?? null;
const en = (text: string) => calculate(text, 'en')?.text ?? null;

test('everyday sums', () => {
  expect(vi('15% * 230')).toBe('34,5');
  expect(en('15% * 230')).toBe('34.5');
  expect(vi('1250000 / 3')).toBe('416.666,67');
  expect(vi('1.250.000 / 3')).toBe('416.666,67');
  expect(en('1,250,000/3')).toBe('416,666.67');
  expect(vi('3 x 4')).toBe('12');
  expect(vi('3x4 =')).toBe('12');
  expect(vi('(3 + 4) × 2 - 1')).toBe('13');
  expect(vi('10 ÷ 4')).toBe('2,5');
  expect(vi('2 + 3 * 4')).toBe('14');
  expect(vi('10 - 2 - 3')).toBe('5');
  expect(vi('100 / 10 / 2')).toBe('5');
  expect(vi('2^10')).toBe('1.024');
  expect(vi('2^3^2')).toBe('512');
  expect(vi('-2^2')).toBe('-4');
  expect(vi('5 * -3')).toBe('-15');
  expect(vi('0,1 + 0,2')).toBe('0,3');
  expect(vi('5 - 5')).toBe('0');
  expect(vi('0 * -1')).toBe('0');
});

test('a percentage added to a number is a part of that number', () => {
  expect(vi('200 + 10%')).toBe('220');
  expect(vi('200.000 - 15%')).toBe('170.000');
  expect(vi('10% + 5%')).toBe('0,15');
  expect(vi('200 + 10% * 50')).toBe('205');
  expect(vi('50% * 50%')).toBe('0,25');
});

test('numbers follow the language only where they are ambiguous', () => {
  // A sum that keeps the number as it is.
  const read = (text: string, lang: 'vi' | 'en') => {
    const [mark, other] = lang === 'vi' ? [',', '.'] : ['.', ','];
    const shown = calculate(`${text} * 1`, lang)?.text;
    return shown === undefined ? null : Number(shown.replaceAll(other, '').replace(mark, '.'));
  };
  expect(read('1.250', 'vi')).toBe(1250);
  expect(read('1.250', 'en')).toBe(1.25);
  expect(read('1,250', 'vi')).toBe(1.25);
  expect(read('1,250', 'en')).toBe(1250);
  for (const lang of ['vi', 'en'] as const) {
    expect(read('1.5', lang)).toBe(1.5);
    expect(read('1,5', lang)).toBe(1.5);
    expect(read('0.125', lang)).toBe(0.125);
    expect(read('0,125', lang)).toBe(0.125);
    expect(read('1.250.000', lang)).toBe(1250000);
    expect(read('1.250.000,5', lang)).toBe(1250000.5);
    expect(read('1,250,000.5', lang)).toBe(1250000.5);
    expect(read('.5', lang)).toBe(0.5);
    for (const bad of ['1.25.000', '1.250,00.5', '1,2,3', '0912', '1..5', '', '5,']) {
      expect(read(bad, lang), bad).toBeNull();
    }
  }
});

test('one number tells how the others are written', () => {
  expect(vi('1,250,000 + 10,000')).toBe('1.260.000');
  expect(en('1.250.000 + 10.000')).toBe('1,260,000');
  // Either reading would surprise someone by a factor of a thousand.
  expect(vi('1.5 + 1.250')).toBeNull();
  expect(vi('35.000 * 1.5')).toBeNull();
  expect(vi('35.000 * 1,5')).toBe('52.500');
  expect(en('35,000 * 1,5')).toBeNull();
  expect(en('35.000 * 1.5')).toBe('52.5');
  expect(vi('1.250 + 1,5')).toBe('1.251,5');
  expect(vi('1.5 + 2,5')).toBeNull();
  expect(decimalMark(['1.250', '3'], 'vi')).toBe(',');
  expect(decimalMark(['1.250', '3'], 'en')).toBe('.');
});

test('sums are exact', () => {
  expect(vi('0,1 + 0,2 - 0,3')).toBe('0');
  expect(vi('1 / (0,1 + 0,2 - 0,3)')).toBeNull();
  expect(vi('1/3 + 1/3 + 1/3 - 1')).toBe('0');
  expect(vi('10^400 / 10^399')).toBe('10');
  expect(vi('2^0,5 * 2^0,5')).toBe('2');
  expect(vi('2^0,5 * 2^0,5 - 2')).toBe('0');
  expect(vi('(-8)^(1/3)')).toBeNull();
  expect(vi('2^-2')).toBe('0,25');
  expect(vi('0^0')).toBe('1');
  for (const none of ['5 / (1 / 0)', '5 / (3 - 3)', '0^-1', '1 / 0 * 0', '9^9^9^9', '10^400', '0,5^99999']) {
    expect(vi(none), none).toBeNull();
  }
});

test('years, dates and telephone numbers are no sure sums', () => {
  const sure = (text: string) => calculate(text, 'vi')?.sure;
  for (const text of [
    '2025-2026',
    '7-11',
    '1900-1234',
    '1800-1090',
    '555-123-4567',
    '+84-912-345-678',
    '30/4',
    '24/7',
    '12/2026',
    '2026/12',
    '2025/2026',
    '4 day week',
    '40 hour week',
    '16/9',
    '27-12-26',
  ]) {
    expect(sure(text), text).toBe(false);
  }
  for (const text of ['2025 - 2026', '100-30-20', '30 / 4', '30/4 =', '24/6', '100/3', '10/5/2', '1250.75/12']) {
    expect(sure(text), text).toBe(true);
  }
});

test('units', () => {
  expect(vi('5 inch cm')).toBe('12,7 cm');
  expect(en('5 inch to cm')).toBe('12.7 cm');
  expect(vi('5in cm')).toBe('12,7 cm');
  expect(vi('5" sang cm')).toBe('12,7 cm');
  expect(vi('5 cm in inch')).toBe('1,9685 inch');
  expect(vi('1/2 inch mm')).toBe('12,7 mm');
  expect(vi('70 kg lb')).toBe('154,32 lb');
  expect(vi('2 tấn kg')).toBe('2.000 kg');
  expect(vi('1 dặm km')).toBe('1,609344 km');
  expect(vi('90 phút giờ')).toBe('1,5 giờ');
  expect(vi('1,5 giờ ra phút')).toBe('90 phút');
  expect(vi('100 km/h mph')).toBe('62,1371 mph');
  expect(vi('50 m² ft2')).toBe('538,2 ft2');
  expect(vi('2 GB MB')).toBe('2.048 MB');
  expect(vi('37,5 c f')).toBe('99,5 °F');
  expect(vi('-40 °F °C')).toBe('-40 °C');
  expect(vi('0 c f')).toBe('32 °F');
  expect(vi('1 dam m')).toBe('10 m');
  expect(vi('3 cân lb')).toBe('6,6139 lb');
  expect(vi('36 km/h m/s')).toBe('10 m/s');
  expect(vi('70-60 kg g')).toBe('10.000 g');
  expect(vi('-5 m cm')).toBe('-500 cm');
});

test('other text is not a sum', () => {
  for (const text of [
    '',
    '15',
    '15%',
    '-5',
    '(5)',
    'nhạc lofi',
    'iphone 15',
    '7-zip',
    'c++ 20',
    '5 / 0',
    '3 4',
    '2 (3)',
    '27/12/2026',
    '2026-12-27',
    '27/12/26',
    '12/27/26',
    '60-70 kg lb',
    '60 - 70 kg lb',
    '3 can lb',
    '0912-345-678',
    '192.168.1.1',
    '5 inch',
    '5 inch kg',
    '5 cm cm',
    '5 inch màn hình',
    '10 phút thiền',
    'https://a.vn/1-2',
    '3 + abc',
    ')3+4',
    '3+4)',
    `1${'+1'.repeat(80)}`,
  ]) {
    expect(vi(text), text).toBeNull();
    expect(en(text), text).toBeNull();
  }
});

test('the result so far stays while the next part is typed', () => {
  expect(vi('15 * 3 +')).toBe('45');
  expect(vi('15 * 3 + (')).toBe('45');
  expect(vi('2 * (3 + 4')).toBe('14');
  expect(vi('15 *')).toBeNull();
  expect(['10 * 2', '10 * 2,', '10 * 2,5'].map(vi)).toEqual(['20', '20', '25']);
});

test('results are neither cut short in silence nor full of noise', () => {
  expect(format(246.912, 'vi')).toBe('246,912');
  expect(format(1 / 3, 'vi')).toBe('0,3333');
  expect(format(10 / 3, 'vi')).toBe('3,3333');
  expect(format(1e9 / 3, 'vi')).toBe('333.333.333,33');
  expect(format(1e12 / 3, 'en')).toBe('333,333,333,333.33');
  expect(format(1.1 * 1.1, 'vi')).toBe('1,21');
  expect(format(1234567 * 7654321, 'vi')).toBe('9.449.772.114.007');
  expect(format(2 ** 100, 'vi')).toBe('1,26765e30');
  expect(vi('123456789 * 987654321')).toBe('1,21933e17');
  expect(format(1e15, 'en')).toBe('1e15');
  expect(format(2.5e20, 'en')).toBe('2.5e20');
  expect(format(-0.00000012, 'en')).toBe('-1.2e-7');
  expect(format(-0.0000001 * 0, 'vi')).toBe('0');
});
