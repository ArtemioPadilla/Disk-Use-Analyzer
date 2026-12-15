/// <reference types="vitest" />
import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    environment: 'jsdom',
    globals: true,
    // Only our own sources — never the Astro build output.
    include: ['src/**/*.test.{ts,tsx}', 'scripts/**/*.test.mjs'],
    // The panel's stylesheet is read as text by a test (no reordering, motion
    // and contrast queries present); every other CSS stays stubbed.
    css: { include: [/panel\.css/] },
  },
});
