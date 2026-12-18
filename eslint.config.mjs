import js from '@eslint/js';
import prettier from 'eslint-config-prettier/flat';
import reactHooks from 'eslint-plugin-react-hooks';
import reactRefresh from 'eslint-plugin-react-refresh';
import { defineConfig, globalIgnores } from 'eslint/config';
import globals from 'globals';
import tseslint from 'typescript-eslint';

export default defineConfig([
  globalIgnores(['**/dist/**', '**/target/**', '**/src-tauri/**', 'website/js/gen/**', 'website/pets/**']),
  {
    files: ['apps/desktop/src/**/*.{ts,tsx}', 'packages/*/src/**/*.ts'],
    extends: [
      js.configs.recommended,
      tseslint.configs.recommended,
      reactHooks.configs.flat.recommended,
      reactRefresh.configs.vite,
    ],
    languageOptions: { globals: globals.browser },
  },
  {
    files: ['apps/desktop/vite.config.ts', 'website/src/**/*.ts'],
    extends: [js.configs.recommended, tseslint.configs.recommended],
  },
  { files: ['scripts/**/*.mjs'], extends: [js.configs.recommended], languageOptions: { globals: globals.node } },
  { files: ['website/js/**/*.js'], extends: [js.configs.recommended], languageOptions: { globals: globals.browser } },
  // Prettier owns formatting; keep this last.
  prettier,
]);
