import { globalIgnores } from 'eslint/config'
import { defineConfigWithVueTs, vueTsConfigs } from '@vue/eslint-config-typescript'
import pluginVue from 'eslint-plugin-vue'

// prototype/ builds on the app, never the other way round: its fake Host and experimental pages must not ship.
// This is the early warning; vite.config.ts fails the build on any route a lint selector cannot see.
const PROTOTYPE = '/(^|\\/)prototype(\\/|$)/'
const message = 'The app never imports apps/web/prototype/ (docs/dev.md).'

// Correctness rules only; there is no formatter rule set, so lint never fights over layout.
export default defineConfigWithVueTs(
  { name: 'app/files-to-lint', files: ['**/*.{ts,mts,vue}'] },
  globalIgnores(['**/dist/**', '**/dist-port/**']),
  pluginVue.configs['flat/essential'],
  vueTsConfigs.recommended,
  // The folder names the page (apps/web/prototype/pages.ts).
  { name: 'prototype/page-files', files: ['prototype/pages/*/Page.vue'], rules: { 'vue/multi-word-component-names': 'off' } },
  {
    name: 'app/no-prototype-imports',
    files: ['**/*.{ts,mts,vue}'],
    ignores: ['prototype/**'],
    rules: {
      'no-restricted-syntax': [
        'error',
        ...[
          `ImportDeclaration > Literal.source[value=${PROTOTYPE}]`,
          `ExportNamedDeclaration > Literal.source[value=${PROTOTYPE}]`,
          `ExportAllDeclaration > Literal.source[value=${PROTOTYPE}]`,
          `ImportExpression > Literal.source[value=${PROTOTYPE}]`,
          `ImportExpression > TemplateLiteral.source > TemplateElement[value.raw=${PROTOTYPE}]`,
          `CallExpression[callee.property.name='glob'] Literal[value=${PROTOTYPE}]`,
          // Also what `new Worker(new URL(…))` and `new SharedWorker(new URL(…))` bundle.
          `NewExpression[callee.name='URL'] > Literal[value=${PROTOTYPE}]`,
          `NewExpression[callee.name='URL'] > TemplateLiteral > TemplateElement[value.raw=${PROTOTYPE}]`,
        ].map((selector) => ({ selector, message })),
      ],
    },
  },
)
