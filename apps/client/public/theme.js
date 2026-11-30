// Applies the saved or system color scheme before the first paint; the CSP forbids inline scripts.
try {
  const mode = localStorage.getItem("localtake-theme");
  // Dark like the native studio unless light or system was chosen.
  const dark =
    mode !== "light" &&
    (mode !== "system" || matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.classList.toggle("dark", dark);
  document
    .querySelector('meta[name="theme-color"]')
    ?.setAttribute("content", dark ? "#0a0a0a" : "#ffffff");
} catch {
  /* The application applies the theme again after loading. */
}
