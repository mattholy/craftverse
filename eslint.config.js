import vue from 'eslint-plugin-vue'
import parser from 'vue-eslint-parser'
import ts from 'typescript-eslint'
import globals from 'globals'

export default [
  {
    ignores: [
      '**/dist/**',
      '**/generated/**',
      '**/coverage/**',
      'target/**',
      'design/**',
      'game/content/resources/mc/**',
      'game/content/resources/.mc/**',
      'game/content/resources/default/assets/**',
      'mod_sdk/**',
      'playwright-report/**',
      'test-results/**',
    ],
  },
  ...ts.configs.recommended,
  ...vue.configs['flat/essential'],
  { languageOptions: { globals: globals.node }, rules: { 'no-undef': 'error' } },
  {
    files: [
      'game/client/src/**/*.{ts,vue}',
      'server/panel/src/**/*.{ts,vue}',
      'scripts/performance.mjs',
      'scripts/pages-rehearsal.mjs',
    ],
    languageOptions: {
      globals: {
        ...globals.browser,
        __SHA__: 'readonly',
        __DIRTY__: 'readonly',
        __BUILD__: 'readonly',
        __DEFAULT_PACK__: 'readonly',
        __RENDER_PROBE__: 'readonly',
      },
    },
  },
  {
    files: ['**/*.vue'],
    languageOptions: { parser, parserOptions: { parser: ts.parser } },
    rules: {
      'vue/multi-word-component-names': 'off',
      'vue/no-bare-strings-in-template': [
        'error',
        {
          allowlist: ['·', '→', '°', '/', 'm', 'ms', 'WebGPU', 'WebGL2', 'WGPU　/　WEBGPU'],
        },
      ],
    },
  },
  { files: ['**/*.d.ts'], rules: { 'no-undef': 'off' } },
]
