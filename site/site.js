(function () {
  const root = document.documentElement;
  const reducedMotion =
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  /* Theme toggle */
  const themeBtn = document.querySelector("[data-theme-toggle]");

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

  /* Hero stagger reveal */
  const staggerBlocks = document.querySelectorAll(".t-stagger");
  if (staggerBlocks.length > 0) {
    if (reducedMotion) {
      staggerBlocks.forEach(function (el) {
        el.classList.add("is-shown");
      });
    } else {
      window.requestAnimationFrame(function () {
        staggerBlocks.forEach(function (el) {
          el.classList.add("is-shown");
        });
      });
    }
  }

  /* Click-to-copy (Discord row) */
  document.querySelectorAll("[data-copy]").forEach(function (btn) {
    btn.addEventListener("click", function () {
      const val = btn.getAttribute("data-copy");
      const badge = btn.querySelector(".copy-badge");
      if (!val) return;
      if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
        navigator.clipboard.writeText(val).catch(function () {});
      }
      if (badge) {
        badge.textContent = "copied";
        window.setTimeout(function () {
          badge.textContent = "";
        }, 1800);
      }
    });
  });

  /* Scroll progress fallback & back-to-top */
  const toTopBtn = document.querySelector(".totop");
  const supportsScrollTimeline =
    typeof CSS !== "undefined" &&
    typeof CSS.supports === "function" &&
    CSS.supports("animation-timeline", "scroll()");

  function onScroll() {
    if (!supportsScrollTimeline) {
      const maxScroll = document.documentElement.scrollHeight - window.innerHeight;
      const ratio = maxScroll > 0 ? Math.min(1, Math.max(0, window.scrollY / maxScroll)) : 0;
      root.style.setProperty("--scroll-progress", ratio.toFixed(4));
    }
    if (toTopBtn) {
      toTopBtn.classList.toggle("visible", window.scrollY > 280);
    }
  }

  window.addEventListener("scroll", onScroll, { passive: true });
  onScroll();

  if (toTopBtn) {
    toTopBtn.addEventListener("click", function () {
      window.scrollTo({ top: 0, behavior: reducedMotion ? "auto" : "smooth" });
    });
  }
})();
