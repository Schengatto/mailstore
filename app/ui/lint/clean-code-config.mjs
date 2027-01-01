import js from '@eslint/js'
import globals from 'globals'
import tseslint from 'typescript-eslint'
import noCommentsRule from './no-comments-rule.mjs'

const SIZE_RULES_OFF = {
  'max-lines': 'off',
  'max-lines-per-function': 'off',
  complexity: 'off',
  'max-depth': 'off',
  'max-params': 'off',
}

const LITERAL_TEXT_PATTERN = '/[A-Za-z]/'
const TRANSLATABLE_ATTRIBUTES = '/^(alt|title|placeholder|aria-label)$/'
const I18N_MESSAGE = 'User-facing text must go through an i18n key.'

const TEMPLATE_WITH_TEXT = `TemplateLiteral:has(> TemplateElement[value.raw=${LITERAL_TEXT_PATTERN}])`
const STRING_WITH_TEXT = `Literal[value=${LITERAL_TEXT_PATTERN}]`
const VISIBLE_POSITIONS = [
  'JSXElement > JSXExpressionContainer',
  'JSXFragment > JSXExpressionContainer',
  `JSXAttribute[name.name=${TRANSLATABLE_ATTRIBUTES}] > JSXExpressionContainer`,
]
const TEXT_CARRIERS = [TEMPLATE_WITH_TEXT, STRING_WITH_TEXT]

function textInBranches(position) {
  return TEXT_CARRIERS.flatMap((carrier) => [
    `${position} > ConditionalExpression > ${carrier}.consequent`,
    `${position} > ConditionalExpression > ${carrier}.alternate`,
    `${position} > LogicalExpression[operator!="??"] > ${carrier}`,
  ])
}

const literalTextSelectors = [
  `JSXText[value=${LITERAL_TEXT_PATTERN}]`,
  `JSXExpressionContainer > ${STRING_WITH_TEXT}`,
  `JSXAttribute[name.name=${TRANSLATABLE_ATTRIBUTES}] > ${STRING_WITH_TEXT}`,
  ...VISIBLE_POSITIONS.map((position) => `${position} > ${TEMPLATE_WITH_TEXT}`),
  ...VISIBLE_POSITIONS.flatMap(textInBranches),
].map((selector) => ({ selector, message: I18N_MESSAGE }))

const skipNonCode = { skipBlankLines: true, skipComments: true }

export function buildCleanCodeConfig(settings) {
  const sizeRules = {
    'max-lines': ['error', { max: settings.maxLines, ...skipNonCode }],
    'max-lines-per-function': ['error', { max: settings.maxLinesPerFunction, ...skipNonCode }],
    complexity: ['error', settings.complexity],
    'max-depth': ['error', settings.maxDepth],
    'max-params': ['error', settings.maxParams],
  }

  const config = [
    { ignores: ['dist/**', 'node_modules/**'] },
    { linterOptions: { noInlineConfig: true } },
    js.configs.recommended,
    ...tseslint.configs.recommended,
    { files: ['src/**'], languageOptions: { globals: globals.browser } },
    { files: ['**/*.{ts,mjs}', 'lint/**'], languageOptions: { globals: globals.node } },
    {
      files: ['**/*.{ts,tsx,mjs}'],
      plugins: { 'clean-code': { rules: { 'no-comments': noCommentsRule } } },
      rules: { ...sizeRules, 'clean-code/no-comments': 'error' },
    },
    {
      files: ['**/*.tsx'],
      rules: { 'no-restricted-syntax': ['error', ...literalTextSelectors] },
    },
    {
      files: ['**/*.test.{ts,tsx,mjs}'],
      rules: { ...SIZE_RULES_OFF, 'no-restricted-syntax': 'off' },
    },
  ]

  if (settings.debt.length > 0) {
    config.push({ files: settings.debt, rules: SIZE_RULES_OFF })
  }
  if (settings.commentAllowlist.length > 0) {
    config.push({ files: settings.commentAllowlist, rules: { 'clean-code/no-comments': 'off' } })
  }

  return config
}
