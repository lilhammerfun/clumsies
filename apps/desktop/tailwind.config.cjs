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
        muted: { DEFAULT: 'var(--panel)', foreground: 'var(--muted-foreground)' },
        accent: { DEFAULT: 'var(--emphasis)', foreground: 'var(--foreground)' },
        destructive: 'var(--destructive)',
        highlight: 'var(--highlight)',
        selected: 'var(--selected)',
        scrim: 'var(--scrim)',
      },
      boxShadow: {
        popup: '0 8px 24px var(--popover-shadow)',
        dialog: '0 20px 80px var(--dialog-shadow)',
      },
      fontFamily: {
        sans: ['-apple-system', 'BlinkMacSystemFont', 'PingFang SC', 'Helvetica Neue', 'sans-serif'],
      },
    },
  },
}
