import js from '@eslint/js';
import prettier from 'eslint-config-prettier/flat';
import reactHooks from 'eslint-plugin-react-hooks';
import reactRefresh from 'eslint-plugin-react-refresh';
import { defineConfig, globalIgnores } from 'eslint/config';
import globals from 'globals';
import tseslint from 'typescript-eslint';

const src = 'apps/desktop/src';
const restrict = (...patterns) => ({ 'no-restricted-imports': ['error', { patterns }] });
const windowImports = {
  group: ['@/app', '@/app/**', '@/windows', '@/windows/**'],
  message: 'Only entry points and windows can import window code.',
};
const featureImports = {
  group: ['@/features', '@/features/**'],
  message: 'Use relative imports inside a feature. Compose features in a window.',
};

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
  {
    files: [src + '/{components,shared,features}/**/*.{ts,tsx}'],
    rules: restrict(windowImports, featureImports),
  },
  {
    files: [src + '/{app,windows}/**/*.{ts,tsx}'],
    rules: restrict({ group: ['@/features/*/**'], message: 'Import features through their public index.' }),
  },
  // Prettier owns formatting; keep this last.
  prettier,
]);
