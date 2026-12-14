(function () {
  const root = document.documentElement;
  const themeBtn = document.querySelector("[data-theme-toggle]");
  const menuBtn = document.getElementById("menu-btn");
  const menu = document.getElementById("menu");
  const toTopBtn = document.querySelector(".totop");

  function effectiveTheme() {
    const explicit = root.getAttribute("data-theme");
    if (explicit === "light" || explicit === "dark") return explicit;
    return window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches
      ? "dark"
      : "light";
  }

  function syncThemeButton() {
    if (!themeBtn) return;
    const isDark = effectiveTheme() === "dark";
    themeBtn.setAttribute("aria-pressed", String(isDark));
    themeBtn.setAttribute("aria-label", isDark ? "Switch to light mode" : "Switch to dark mode");
  }

  if (themeBtn) {
    syncThemeButton();
    themeBtn.addEventListener("click", function () {
      const next = effectiveTheme() === "dark" ? "light" : "dark";
      root.setAttribute("data-theme", next);
      try {
        localStorage.setItem("theme", next);
      } catch (_) {}
      syncThemeButton();
    });
  }

  if (menuBtn && menu) {
    menuBtn.addEventListener("click", function () {
      const open = !menu.hidden;
      menu.hidden = open;
      menuBtn.setAttribute("aria-expanded", String(!open));
    });

    document.addEventListener("click", function (ev) {
      if (!menu.hidden && !menu.contains(ev.target) && !menuBtn.contains(ev.target)) {
        menu.hidden = true;
        menuBtn.setAttribute("aria-expanded", "false");
      }
    });
  }

  function onScroll() {
    const maxScroll = document.documentElement.scrollHeight - window.innerHeight;
    const ratio = maxScroll > 0 ? Math.min(1, Math.max(0, window.scrollY / maxScroll)) : 0;
    root.style.setProperty("--scroll-progress", ratio.toFixed(4));
    if (toTopBtn) {
      toTopBtn.classList.toggle("visible", window.scrollY > 280);
    }
  }

  window.addEventListener("scroll", onScroll, { passive: true });
  onScroll();

  if (toTopBtn) {
    toTopBtn.addEventListener("click", function () {
      window.scrollTo({ top: 0, behavior: "smooth" });
    });
  }
})();
