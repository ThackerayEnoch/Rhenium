import { expect, it } from 'vite-plus/test';
import { utils, write } from 'xlsx';
import { parseUserWorkbook, userGenerationDraft } from './userImport';

for (const bookType of ['xls', 'xlsx'] as const) {
  it(`reads the legacy ${bookType} user columns and preserves leading zeros`, async () => {
    const wb = utils.book_new();
    utils.book_append_sheet(
      wb,
      utils.aoa_to_sheet([['旧模板'], [], [], [], [], ['', '001234', '甲', '课程']]),
      '用户',
    );
    const bytes: ArrayBuffer = write(wb, { bookType, type: 'array' });
    const file = new File([bytes], `accounts.${bookType}`);
    await expect(parseUserWorkbook(file)).resolves.toEqual([
      { username: '001234', student_no: '001234', nickname: '课程甲' },
    ]);
  });
}

it('keeps line alignment and leaves generation to the server', () => {
  const draft = userGenerationDraft('alice\n\nbob', '甲\n\n乙', '', false, true, null);
  expect(draft).toEqual({
    need_change_password: true,
    items: [
      { username: 'alice', nickname: '甲' },
      { username: 'bob', nickname: '乙' },
    ],
  });
});
