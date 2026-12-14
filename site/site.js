(function () {
  const root = document.documentElement;
  const reducedMotion =
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  /* Theme switcher */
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

  /* transitions.dev: Menu dropdown orchestration */
  const menuBtn = document.getElementById("menu-btn");
  const menu = document.getElementById("menu");
  const closeMs =
    parseFloat(getComputedStyle(root).getPropertyValue("--dropdown-close-dur")) || 150;
  let closeTimer = 0;

  function setMenuClosedState() {
    if (!menu) return;
    menu.classList.remove("is-open", "is-closing");
    menu.setAttribute("aria-hidden", "true");
    if ("inert" in menu) menu.inert = true;
  }

  function openDropdown() {
    if (!menu || !menuBtn) return;
    window.clearTimeout(closeTimer);
    menu.removeAttribute("aria-hidden");
    if ("inert" in menu) menu.inert = false;
    menu.classList.remove("is-closing");
    menu.classList.add("is-open");
    menuBtn.setAttribute("aria-expanded", "true");
  }

  function closeDropdown(returnFocus) {
    if (!menu || !menuBtn || !menu.classList.contains("is-open")) return;
    window.clearTimeout(closeTimer);
    menu.classList.remove("is-open");
    menuBtn.setAttribute("aria-expanded", "false");
    if (reducedMotion) {
      setMenuClosedState();
    } else {
      menu.classList.add("is-closing");
      closeTimer = window.setTimeout(setMenuClosedState, closeMs);
    }
    if (returnFocus) {
      menuBtn.focus();
    }
  }

  if (menuBtn && menu) {
    setMenuClosedState();

    menuBtn.addEventListener("click", function () {
      if (menu.classList.contains("is-open")) {
        closeDropdown(false);
      } else {
        openDropdown();
      }
    });

    menu.addEventListener("click", function (ev) {
      if (ev.target && ev.target.closest("a")) {
        closeDropdown(false);
      }
    });

    document.addEventListener("click", function (ev) {
      if (
        menu.classList.contains("is-open") &&
        !menu.contains(ev.target) &&
        !menuBtn.contains(ev.target)
      ) {
        closeDropdown(false);
      }
    });

    document.addEventListener("keydown", function (ev) {
      if (ev.key === "Escape" && menu.classList.contains("is-open")) {
        ev.preventDefault();
        closeDropdown(true);
      }
    });
  }

  /* transitions.dev: Accordion orchestration */
  document.querySelectorAll(".t-acc").forEach(function (acc) {
    const head = acc.querySelector(".t-acc-head");
    if (!head) return;
    head.addEventListener("click", function () {
      const isOpen = acc.getAttribute("data-open") === "true";
      acc.setAttribute("data-open", String(!isOpen));
      head.setAttribute("aria-expanded", String(!isOpen));
    });
  });

  /* transitions.dev: Hero stagger reveal */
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

  /* Scroll-triggered reveals with progressive IO guard */
  const revealItems = Array.from(document.querySelectorAll("[data-reveal]"));
  if (revealItems.length > 0) {
    if (reducedMotion || typeof window.IntersectionObserver !== "function") {
      revealItems.forEach(function (el) {
        el.classList.add("is-visible");
      });
    } else {
      const io = new window.IntersectionObserver(
        function (entries) {
          entries.forEach(function (entry) {
            if (entry.isIntersecting) {
              entry.target.classList.add("is-visible");
              io.unobserve(entry.target);
            }
          });
        },
        { threshold: 0.12, rootMargin: "0px 0px -24px 0px" }
      );
      revealItems.forEach(function (el) {
        io.observe(el);
      });
    }
  }

  /* Scroll progress fallback (when native scroll-driven animation isn't supported) & Back-to-top */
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
