import type { Config } from "tailwindcss";

export default {
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  darkMode: "class",
  theme: {
    extend: {
      fontFamily: {
        sans: ['"Plus Jakarta Sans"', '"Geist"', '"Segoe UI Variable"', "system-ui", "sans-serif"],
        display: ['"Geist"', '"Plus Jakarta Sans"', '"Segoe UI Variable"', "system-ui", "sans-serif"],
        mono: ['"Geist Mono"', "ui-monospace", "SFMono-Regular", "monospace"],
      },
      colors: {
        accent: "rgb(var(--accent-rgb) / <alpha-value>)",
        surface: {
          primary: "var(--surface-primary)",
          elevated: "var(--surface-elevated)",
          glass: "var(--surface-glass)",
        },
      },
      transitionTimingFunction: {
        spring: "cubic-bezier(0.32, 0.72, 0, 1)",
      },
    },
  },
  plugins: [],
} satisfies Config;
