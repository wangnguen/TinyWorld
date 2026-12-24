import { expect, test } from 'vitest';

import { withoutSignInPitch } from './reply';

const PITCH =
  'Nhân tiện, nếu bạn đăng nhập tài khoản Google thì sẽ dễ lưu lại lịch sử trò chuyện và quay lại tìm đoạn chat này sau này tiện hơn.';
const SMALL_TALK = 'Hôm nay bạn có đang code hay làm việc gì thú vị không, hay chỉ muốn ngồi nghỉ chút cho đỡ mệt?';

test('drops the sign-in pitch and the small talk after it', () => {
  expect(withoutSignInPitch(`1 inch bằng 2,54 cm.\n\n${PITCH} ${SMALL_TALK}`, '1 inch bằng mấy cm?')).toBe(
    '1 inch bằng 2,54 cm.',
  );
  expect(withoutSignInPitch(`1 inch bằng 2,54 cm. ${PITCH}`, '1 inch?')).toBe('1 inch bằng 2,54 cm.');
  expect(
    withoutSignInPitch('It is 2.54 cm. By the way, sign in to your Google Account to save your chats.', 'an inch?'),
  ).toBe('It is 2.54 cm.');
});

test('keeps what still answers the question', () => {
  expect(withoutSignInPitch(`${PITCH} 1 inch bằng 2,54 cm.\n- 2 inch: 5,08 cm`, '1 inch?')).toBe(
    '1 inch bằng 2,54 cm.\n- 2 inch: 5,08 cm',
  );
  const plain = 'Bạn muốn đổi thêm số nào không?';
  expect(withoutSignInPitch(plain, '1 inch?')).toBe(plain);
});

test('leaves real answers about signing in alone', () => {
  const answer = 'Đăng nhập tài khoản Google rồi mở mục Lịch sử là thấy.';
  expect(withoutSignInPitch(answer, 'xem lịch sử Google ở đâu?')).toBe(answer);
  const steps = 'Mở trang của ngân hàng rồi đăng nhập để xem số dư.';
  expect(withoutSignInPitch(steps, 'xem số dư thế nào?')).toBe(steps);
  const code = '```\n// đăng nhập tài khoản Google để lưu\n```';
  expect(withoutSignInPitch(code, 'viết giúp một dòng chú thích')).toBe(code);
  expect(withoutSignInPitch(PITCH, 'chào')).toBe(PITCH);
});
