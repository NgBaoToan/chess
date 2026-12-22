import { describe, expect, it } from 'vitest';
import { STRINGS, detectLang, setLang, t } from '../src/i18n';

function keys(o: object, prefix = ''): string[] {
  return Object.entries(o).flatMap(([k, v]) =>
    v && typeof v === 'object' && !Array.isArray(v) ? keys(v, `${prefix}${k}.`) : [`${prefix}${k}`],
  );
}

describe('i18n', () => {
  it('has the same keys in every language', () => {
    expect(keys(STRINGS.vi).sort()).toEqual(keys(STRINGS.en).sort());
  });
  it('has ten level names', () => {
    expect(STRINGS.vi.levelNames).toHaveLength(10);
    expect(STRINGS.en.levelNames).toHaveLength(10);
  });
  it('interpolates', () => {
    setLang('en');
    expect(t('reviewing', { move: '5. Nf3' })).toBe('Viewing 5. Nf3');
    setLang('vi');
    expect(t('loadError', { e: 'x' })).toBe('Không mở được: x');
  });
  it('detects Vietnamese', () => {
    expect(detectLang('vi-VN')).toBe('vi');
    expect(detectLang('en-US')).toBe('en');
  });
});
