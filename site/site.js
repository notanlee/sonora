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

  /* Scroll-triggered section reveal via IntersectionObserver */
  const revealNodes = document.querySelectorAll(".reveal");
  if (revealNodes.length > 0) {
    if (reducedMotion || typeof IntersectionObserver !== "function") {
      revealNodes.forEach(function (el) {
        el.classList.add("is-visible");
      });
    } else {
      const revealObserver = new IntersectionObserver(
        function (entries, observer) {
          entries.forEach(function (entry) {
            if (entry.isIntersecting) {
              entry.target.classList.add("is-visible");
              observer.unobserve(entry.target);
            }
          });
        },
        { threshold: 0.08, rootMargin: "0px 0px -24px 0px" }
      );
      revealNodes.forEach(function (el) {
        revealObserver.observe(el);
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

  /* Back-to-top visibility via IntersectionObserver sentinel (no scroll listener) */
  const toTopBtn = document.querySelector(".totop");
  const sentinel = document.querySelector(".scroll-sentinel");
  if (toTopBtn && sentinel && typeof IntersectionObserver === "function") {
    const sentinelObserver = new IntersectionObserver(
      function (entries) {
        entries.forEach(function (entry) {
          toTopBtn.classList.toggle("visible", !entry.isIntersecting);
        });
      },
      { threshold: 0 }
    );
    sentinelObserver.observe(sentinel);
  }

  if (toTopBtn) {
    toTopBtn.addEventListener("click", function () {
      window.scrollTo({ top: 0, behavior: reducedMotion ? "auto" : "smooth" });
    });
  }
})();
