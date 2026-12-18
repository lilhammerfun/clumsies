/** @type {import('tailwindcss').Config} */
module.exports = {
  content: ['./index.html', './src/**/*.{ts,tsx}', '!./src/**/*.test.{ts,tsx}'],
  plugins: [require('./scripts/corners.cjs')],
  theme: {
    extend: {
      colors: {
        background: 'var(--background)',
        foreground: 'var(--foreground)',
        input: 'var(--input)',
        border: 'var(--border)',
        ring: 'var(--ring)',
        popover: { DEFAULT: 'var(--popover)', foreground: 'var(--foreground)' },
        primary: { DEFAULT: 'var(--foreground)', foreground: 'var(--background)' },
        muted: { DEFAULT: 'var(--muted)', foreground: 'var(--muted-foreground)' },
        accent: { DEFAULT: 'var(--emphasis)', foreground: 'var(--foreground)' },
        destructive: 'var(--destructive)',
        wood: 'var(--highlight)',
      },
      fontFamily: {
        sans: ['-apple-system', 'BlinkMacSystemFont', 'Segoe UI', 'Helvetica Neue', 'sans-serif'],
        serif: 'var(--serif)',
      },
    },
  },
}
