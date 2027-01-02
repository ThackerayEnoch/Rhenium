import { expect, it } from 'vite-plus/test';
import { utils, write } from 'xlsx';
import {
  findInternalDuplicates,
  isValidUsername,
  maxBatchUsers,
  maxManualPasswordChars,
  normalizeUsername,
  parseGeneratorLines,
  parseUserWorkbook,
  spreadsheetLimit,
  validateManualPassword,
} from './userImport';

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

it('imports all 2000 data rows and rejects a workbook with a 2001st row', async () => {
  const file = (count: number) => {
    const bytes: ArrayBuffer = write(workbookWithRows(count), { bookType: 'xlsx', type: 'array' });
    return new File([bytes], 'rows.xlsx');
  };
  expect(maxBatchUsers).toBe(2000);
  const users = await parseUserWorkbook(file(2000));
  expect(users).toHaveLength(2000);
  expect(users[1999]?.student_no).toBe('s2999');
  await expect(parseUserWorkbook(file(2001))).rejects.toThrow('单个工作表最多导入 2000 行');
});

it.each([
  ['alice\n\nbravo', '', 'Row-A7!\nOrphan!\nRow-B8!', '第 2 行缺少用户名'],
  ['alice', '\n额外昵称', undefined, '第 2 行缺少用户名'],
  ['alice', '', 'Row-A7!\nOrphan!', '第 2 行缺少用户名'],
  ['alice\nbravo', '', 'Row-A7!', '第 2 行缺少密码'],
  ['', '', '', '第 1 行缺少用户名'],
  [
    Array.from({ length: 2001 }, (_, index) => `user${index}`).join('\n'),
    '',
    undefined,
    '第 2001 行超过',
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

it('detects full-batch internal duplicates across chunk boundaries using backend-aligned normalization', () => {
  const rows = [
    { id: 1, username: 'Alice_01', email: 'Team@Example.com', student_no: 'S001' },
    ...Array.from({ length: 99 }, (_, index) => ({
      id: index + 2,
      username: `user_${index + 2}`,
      email: '   ',
      student_no: '',
    })),
    // Row 101 crosses the 100-item chunk boundary
    { id: 101, username: ' alice_01 ', email: 'other@example.com', student_no: 's001' },
    { id: 102, username: 'user_102', email: 'team@example.com', student_no: ' S001 ' },
  ];

  const dupes = findInternalDuplicates(rows);
  // Row 1 collides on username (with 101), email (with 102), and case-sensitive student_no (with 102)
  expect(dupes.get(1)).toEqual(['username', 'email', 'student_no']);
  // Row 101 collides ONLY on username (its student_no 's001' differs in case from 'S001')
  expect(dupes.get(101)).toEqual(['username']);
  // Row 102 collides on email (case-insensitive) and student_no (trimmed case-sensitive)
  expect(dupes.get(102)).toEqual(['email', 'student_no']);
  // Blank/whitespace optional email & student_no on rows 2..100 must NEVER collide
  expect(dupes.size).toBe(3);
});

it('validates usernames strictly as ASCII before lowercasing (matching backend shared.rs)', () => {
  expect(isValidUsername('Alice_01')).toBe(true);
  expect(normalizeUsername(' Alice_01 ')).toBe('alice_01');
  // Unicode Kelvin sign U+212A folds to 'k' under JS toLowerCase(), but must be rejected as non-ASCII
  expect(isValidUsername('\u212aabc')).toBe(false);
  expect(normalizeUsername('\u212aabc')).toBe('\u212aabc');
  expect(isValidUsername('İabc')).toBe(false);
});

it('validates MANUAL_PER_ROW passwords with technical guardrails only and never echoes values', () => {
  expect(maxManualPasswordChars).toBe(128);
  for (const valid of [
    '1',
    '123456',
    'weak',
    'pass word',
    ' 123456 ',
    '密码123',
    'reset1',
    'a'.repeat(128),
    '😀'.repeat(128),
  ]) {
    expect(validateManualPassword(valid)).toBeNull();
  }

  for (const [value, expected] of [
    ['', '缺少密码'],
    ['   ', '缺少密码'],
    ['secret\tline', '控制字符'],
    ['secret\u0000null', '控制字符'],
    ['secret\u007fdel', '控制字符'],
    ['secret\u0085c1', '控制字符'],
    ['x'.repeat(129), '128'],
    ['😀'.repeat(129), '128'],
    ['reset', '保留值 reset'],
    ['RESET', '保留值 reset'],
    [' ReSeT ', '保留值 reset'],
  ] as const) {
    const err = validateManualPassword(value);
    expect(err).toContain(expected);
    if (value.trim() && value.trim().toLowerCase() !== 'reset') {
      expect(err).not.toContain(value);
    }
  }

  const remembered = new Map<number, string>();
  const rows = parseGeneratorLines('stu_01\nstu_02', '', '123456\n 密码 1 ', (id, pwd) =>
    remembered.set(id, pwd),
  );
  expect(rows).toEqual([
    { id: 1, username: 'stu_01', nickname: undefined },
    { id: 2, username: 'stu_02', nickname: undefined },
  ]);
  expect([...remembered]).toEqual([
    [1, '123456'],
    [2, ' 密码 1 '],
  ]);

  expect(() => parseGeneratorLines('stu_01\nstu_02', '', '123456\n ReSeT ')).toThrow(
    '第 2 行密码不能使用保留值 reset。',
  );
  expect(() => parseGeneratorLines('stu_01', '', 'bad\tsecret')).toThrow(
    '第 1 行密码不能包含控制字符。',
  );
  expect(() => parseGeneratorLines('stu_01', '', 'p'.repeat(129))).toThrow(
    '第 1 行密码长度不能超过 128 个字符。',
  );
});
