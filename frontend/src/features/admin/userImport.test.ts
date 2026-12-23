import { expect, it } from 'vite-plus/test';
import { utils, write } from 'xlsx';
import { parseUserWorkbook, spreadsheetLimit, parseGeneratorLines } from './userImport';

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

it('keeps line alignment and excludes password material from the draft', () => {
  const passwords = new Map<number, string>();
  const draft = parseGeneratorLines(
    'alice\r\n\r\nbravo\r\n',
    '甲\r\n\r\n乙\r\n',
    'Row-A7!\r\n\r\nRow-B8!\r\n',
    (id, value) => passwords.set(id, value),
  );
  expect(draft).toEqual([
    { id: 1, username: 'alice', nickname: '甲' },
    { id: 3, username: 'bravo', nickname: '乙' },
  ]);
  expect([...passwords]).toEqual([
    [1, 'Row-A7!'],
    [3, 'Row-B8!'],
  ]);
});

function workbookWithRows(count: number) {
  const book = utils.book_new();
  utils.book_append_sheet(
    book,
    utils.aoa_to_sheet([
      ['旧模板'],
      [],
      [],
      [],
      [],
      ...Array.from({ length: count }, (_, index) => ['', `s${1000 + index}`, '访客', 'A组']),
    ]),
    '用户',
  );
  return book;
}

it('accepts a workbook of exactly 5 MiB and rejects a valid workbook one byte larger', async () => {
  const book = workbookWithRows(1);
  const fillerRows = 180;
  const encode = (characters: number): ArrayBuffer => {
    const quotient = Math.floor(characters / fillerRows);
    const remainder = characters % fillerRows;
    book.Sheets['附表'] = utils.aoa_to_sheet(
      Array.from({ length: fillerRows }, (_, i) => ['x'.repeat(quotient + Number(i < remainder))]),
    );
    return write(book, { bookType: 'xlsx', type: 'array', compression: false });
  };
  utils.book_append_sheet(book, utils.aoa_to_sheet([['x']]), '附表');
  const limit = 5 * 1024 * 1024;
  expect(spreadsheetLimit).toBe(limit);
  // The uncompressed second worksheet grows by one byte per extra ASCII character.
  const characters = fillerRows + limit - encode(fillerRows).byteLength;
  const exact = new File([encode(characters)], 'exact.xlsx');
  const oversized = new File([encode(characters + 1)], 'oversized.xlsx');
  expect(exact.size).toBe(limit);
  expect(oversized.size).toBe(limit + 1);
  await expect(parseUserWorkbook(exact)).resolves.toEqual([
    { username: 's1000', student_no: 's1000', nickname: 'A组访客' },
  ]);
  await expect(parseUserWorkbook(oversized)).rejects.toThrow('请选择不超过 5 MB');
});

it('imports all 500 data rows and rejects a workbook with a 501st row', async () => {
  const file = (count: number) => {
    const bytes: ArrayBuffer = write(workbookWithRows(count), { bookType: 'xlsx', type: 'array' });
    return new File([bytes], 'rows.xlsx');
  };
  const users = await parseUserWorkbook(file(500));
  expect(users).toHaveLength(500);
  expect(users[499]?.student_no).toBe('s1499');
  await expect(parseUserWorkbook(file(501))).rejects.toThrow('单个工作表最多导入 500 行');
});

it.each([
  ['alice\n\nbravo', '', 'Row-A7!\nOrphan!\nRow-B8!', '第 2 行缺少用户名'],
  ['alice', '\n额外昵称', undefined, '第 2 行缺少用户名'],
  ['alice', '', 'Row-A7!\nOrphan!', '第 2 行缺少用户名'],
  ['alice\nbravo', '', 'Row-A7!', '第 2 行缺少密码'],
  ['', '', '', '第 1 行缺少用户名'],
  [
    Array.from({ length: 501 }, (_, index) => `user${index}`).join('\n'),
    '',
    undefined,
    '第 501 行超过',
  ],
])(
  'rejects invalid generator alignment at the original line (%#)',
  (names, nicknames, passwords, error) => {
    expect(() => parseGeneratorLines(names, nicknames, passwords)).toThrow(error);
  },
);

it('rejects a workbook row with a missing student number or name at its original position', async () => {
  const book = utils.book_new();
  utils.book_append_sheet(
    book,
    utils.aoa_to_sheet([['旧模板'], [], [], [], [], [], ['', '12', '', '分组']]),
    'Sheet1',
  );
  const file = new File([write(book, { bookType: 'xlsx', type: 'array' })], 'missing.xlsx');
  await expect(parseUserWorkbook(file)).rejects.toThrow('第 7 行需要学号和姓名');
});
