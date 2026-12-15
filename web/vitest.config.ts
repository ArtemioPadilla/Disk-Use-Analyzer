/// <reference types="vitest" />
import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    environment: 'jsdom',
    globals: true,
    // Only our own sources — never the Astro build output.
    include: ['src/**/*.test.{ts,tsx}', 'scripts/**/*.test.mjs'],
    // Every test starts with a Spanish browser (jsdom says "en-US").
    setupFiles: ['src/test-setup.ts'],
    // The panel's stylesheet is read as text by a test (no reordering, motion
    // and contrast queries present); every other CSS stays stubbed.
    css: { include: [/panel\.css/] },
  },
});
