import { buildCleanCodeConfig } from './lint/clean-code-config.mjs'
import settings from './eslint.clean-code.json' with { type: 'json' }

export default [{ ignores: ['src/bindings.ts'] }, ...buildCleanCodeConfig(settings)]
