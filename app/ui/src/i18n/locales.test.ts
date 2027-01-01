import { describe, expect, it } from 'vitest'

type LocaleTree = { [key: string]: string | LocaleTree }

const englishFiles = import.meta.glob<LocaleTree>('../locales/en/*.json', {
  eager: true,
  import: 'default',
})
const italianFiles = import.meta.glob<LocaleTree>('../locales/it/*.json', {
  eager: true,
  import: 'default',
})

function byFileName(files: Record<string, LocaleTree>): LocaleTree {
  return Object.fromEntries(
    Object.entries(files).map(([path, tree]) => [path.split('/').at(-1) ?? path, tree]),
  )
}

function flatten(tree: LocaleTree, prefix = ''): Map<string, string> {
  return new Map(
    Object.entries(tree).flatMap(([key, value]) =>
      typeof value === 'string'
        ? [[`${prefix}${key}`, value] as const]
        : [...flatten(value, `${prefix}${key}.`)],
    ),
  )
}

function placeholders(text: string): string {
  return [...text.matchAll(/\{\{.*?\}\}/g)]
    .map(([match]) => match.replace(/\s/g, ''))
    .sort()
    .join(' ')
}

function localeProblems(source: LocaleTree, translation: LocaleTree): string[] {
  const sourceTexts = flatten(source)
  const translatedTexts = flatten(translation)
  const keys = new Set([...sourceTexts.keys(), ...translatedTexts.keys()])
  return [...keys].flatMap((key) => {
    const original = sourceTexts.get(key)
    const translated = translatedTexts.get(key)
    if (original === undefined) return [`extra ${key}`]
    if (translated === undefined) return [`missing ${key}`]
    if (original.trim() === '' || translated.trim() === '') return [`empty ${key}`]
    return placeholders(original) === placeholders(translated) ? [] : [`placeholders ${key}`]
  })
}

describe('locale parity', () => {
  it('has English locale files to compare', () => {
    expect(Object.keys(englishFiles)).not.toHaveLength(0)
  })

  it('keeps Italian in step with English in every file', () => {
    expect(localeProblems(byFileName(englishFiles), byFileName(italianFiles))).toEqual([])
  })

  it.each([
    ['a missing nested key', { a: { b: 'x', c: 'y' } }, { a: { b: 'x' } }, ['missing a.c']],
    ['an extra key', { a: 'x' }, { a: 'x', b: 'y' }, ['extra b']],
    ['an empty translation', { a: 'x' }, { a: ' ' }, ['empty a']],
    ['an empty source', { a: '' }, { a: 'x' }, ['empty a']],
    ['a lost placeholder', { a: '{{name}}' }, { a: 'name' }, ['placeholders a']],
    ['a renamed placeholder', { a: '{{name}}' }, { a: '{{nome}}' }, ['placeholders a']],
    ['reordered placeholders', { a: '{{x}} {{y}}' }, { a: '{{ y }} {{x}}' }, []],
  ])('reports %s', (_description, source, translation, problems) => {
    expect(localeProblems(source as LocaleTree, translation as LocaleTree)).toEqual(problems)
  })
})
