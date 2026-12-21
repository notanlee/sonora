/// Minimal headless MusicKit JS v3 Widevine DRM audio worker HTML/JS shim.
///
/// Zero UI framework (no React, no Tailwind, no DOM layout chrome).
/// Communicates exclusively via `window.chrome.webview.postMessage` / WebMessage events
/// using the `DrmCommand` and `DrmEvent` JSON contract in `sonora_core::playback::ipc`.
pub const DRM_WORKER_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Sonora DRM Audio Worker</title>
</head>
<body>
<script>
(() => {
  "use strict";

  const MUSICKIT_CDN = "https://js-cdn.music.apple.com/musickit/v3/musickit.js";
  const EQ_FREQS = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
  const TICK_INTERVAL_MS = 250; // ~4 Hz PositionTick

  const state = {
    instance: null,
    loadingPromise: null,
    developerToken: null,
    mediaUserToken: null,
    storefront: "us",
    proxyPort: Number(location.port) || 0,
    fetchPatched: false,
    eqContext: null,
    eqFilters: [],
    eqGains: new Array(10).fill(0),
    eqDrmBlocked: false,
    desiredVolume: 0.85,
    desiredRepeat: "off",
    desiredHighBitrate: true,
    desiredSinkId: "",
    resolvedCatalogIds: new Map(),
    opChain: Promise.resolve(),
    latestReqSeq: 0,
    tickTimer: null,
    lastTickSentAt: 0
  };

  function emit(evt) {
    try {
      if (window.chrome && window.chrome.webview && typeof window.chrome.webview.postMessage === "function") {
        window.chrome.webview.postMessage(evt);
      } else if (typeof window.__sonoraMockEmit === "function") {
        window.__sonoraMockEmit(evt);
      }
    } catch (e) {
      // ignore transport errors during teardown
    }
  }

  function errMessage(err) {
    if (!err) return "Unknown error";
    if (err instanceof Error) return err.message || err.name || String(err);
    return String(err);
  }

  function extractJwtTeamId(jwt) {
    try {
      const parts = String(jwt || "").split(".");
      if (parts.length < 2) return null;
      const b64 = parts[1].replace(/-/g, "+").replace(/_/g, "/");
      const padded = b64 + "=".repeat((4 - (b64.length % 4)) % 4);
      const payload = JSON.parse(atob(padded));
      return payload && payload.iss ? String(payload.iss).toLowerCase() : null;
    } catch {
      return null;
    }
  }

  function rewriteAppleUrl(url) {
    if (!state.proxyPort) return url;
    const base = `http://127.0.0.1:${state.proxyPort}`;
    if (url.startsWith("https://amp-api.music.apple.com/")) {
      return url.replace("https://amp-api.music.apple.com/", `${base}/amp-proxy/`);
    }
    if (url.startsWith("https://api.music.apple.com/")) {
      return url.replace("https://api.music.apple.com/", `${base}/api-proxy/`);
    }
    if (url.startsWith("https://play.itunes.apple.com/")) {
      return url.replace("https://play.itunes.apple.com/", `${base}/play-proxy/`);
    }
    return url;
  }

  function ensureFetchInterceptor() {
    if (state.fetchPatched) return;
    state.fetchPatched = true;
    const origFetch = window.fetch.bind(window);
    window.fetch = async (input, init) => {
      const origUrl =
        typeof input === "string"
          ? input
          : input instanceof URL
            ? input.toString()
            : input.url;

      const isAppleHost =
        origUrl.startsWith("https://amp-api.music.apple.com/") ||
        origUrl.startsWith("https://api.music.apple.com/") ||
        origUrl.startsWith("https://play.itunes.apple.com/");

      if (!isAppleHost) {
        return origFetch(input, init);
      }

      const targetUrl = rewriteAppleUrl(origUrl);
      const headers = new Headers(
        (init && init.headers) || (input instanceof Request ? input.headers : undefined)
      );
      if (state.mediaUserToken && !headers.has("Music-User-Token")) {
        headers.set("Music-User-Token", state.mediaUserToken);
      }

      if (input instanceof Request && targetUrl !== origUrl) {
        const method = (init && init.method) || input.method || "GET";
        let body = init ? init.body : undefined;
        if (body === undefined && method !== "GET" && method !== "HEAD") {
          body = await input.clone().arrayBuffer();
        }
        return origFetch(targetUrl, { ...init, method, headers, body });
      }

      return origFetch(targetUrl, { ...init, headers });
    };
  }

  async function checkWidevine() {
    if (typeof navigator === "undefined" || !navigator.requestMediaKeySystemAccess) {
      return {
        widevine_supported: false,
        detail: "Encrypted Media Extensions (EME) API unavailable in this WebView2 context."
      };
    }
    try {
      await navigator.requestMediaKeySystemAccess("com.widevine.alpha", [
        {
          initDataTypes: ["cenc"],
          audioCapabilities: [
            { contentType: 'audio/mp4;codecs="mp4a.40.2"', robustness: "SW_SECURE_CRYPTO" }
          ]
        }
      ]);
      return {
        widevine_supported: true,
        detail: "Widevine CDM (com.widevine.alpha) active in WebView2."
      };
    } catch (err) {
      return {
        widevine_supported: false,
        detail: `Widevine CDM unavailable: ${errMessage(err)}`
      };
    }
  }

  function loadMusicKitScript() {
    if (window.MusicKit) return Promise.resolve();
    if (state.loadingPromise) return state.loadingPromise;
    state.loadingPromise = new Promise((resolve, reject) => {
      const existing = document.querySelector(`script[src="${MUSICKIT_CDN}"]`);
      if (existing) {
        existing.addEventListener("load", () => resolve());
        existing.addEventListener("error", () => reject(new Error("Failed to load MusicKit JS v3 script")));
        return;
      }
      const script = document.createElement("script");
      script.src = MUSICKIT_CDN;
      script.async = true;
      script.crossOrigin = "anonymous";
      script.onload = () => resolve();
      script.onerror = () => reject(new Error("Failed to load MusicKit JS v3 from Apple CDN"));
      document.head.appendChild(script);
    });
    return state.loadingPromise;
  }

  function getMediaElement() {
    const appleEl = document.getElementById("apple-music-player");
    if (appleEl) return appleEl;
    return document.querySelector("audio, video");
  }

  function getPreciseTime() {
    const appleEl = document.getElementById("apple-music-player");
    if (appleEl && Number.isFinite(appleEl.currentTime) && !appleEl.muted) {
      return appleEl.currentTime;
    }
    const els = document.querySelectorAll("audio, video");
    for (const el of els) {
      if (!el.muted && !el.paused && Number.isFinite(el.currentTime) && el.currentTime > 0) {
        return el.currentTime;
      }
    }
    return Number(state.instance && state.instance.currentPlaybackTime) || 0;
  }

  function getDurationSecs() {
    const dur = Number(state.instance && state.instance.currentPlaybackDuration);
    if (Number.isFinite(dur) && dur > 0) return dur;
    const el = getMediaElement();
    if (el && Number.isFinite(el.duration) && el.duration > 0) return el.duration;
    return 0;
  }

  function stopPositionTicker() {
    if (state.tickTimer !== null) {
      clearInterval(state.tickTimer);
      state.tickTimer = null;
    }
  }

  function startPositionTicker() {
    if (state.tickTimer !== null) return;
    state.tickTimer = setInterval(() => {
      if (!state.instance || !state.instance.isPlaying) {
        stopPositionTicker();
        return;
      }
      const now = performance.now();
      if (now - state.lastTickSentAt < 220) return;
      state.lastTickSentAt = now;
      emit({
        type: "positionTick",
        position_secs: getPreciseTime(),
        duration_secs: getDurationSecs()
      });
    }, TICK_INTERVAL_MS);
  }

  function applyBitrate(high) {
    state.desiredHighBitrate = Boolean(high);
    if (!state.instance) return;
    try {
      const bitrateEnum = window.MusicKit && window.MusicKit.PlaybackBitrate;
      state.instance.bitrate = state.desiredHighBitrate
        ? (bitrateEnum && bitrateEnum.HIGH) || 256
        : (bitrateEnum && bitrateEnum.STANDARD) || 64;
    } catch {
      // ignore read-only bitrate on some MusicKit builds
    }
  }

  function applyRepeat(mode) {
    state.desiredRepeat = mode || "off";
    if (!state.instance) return;
    const numeric = mode === "one" ? 1 : mode === "all" ? 2 : 0;
    try {
      state.instance.repeatMode = numeric;
    } catch {
      // ignore
    }
  }

  function applyVolume(vol) {
    const clamped = Number.isFinite(vol) ? Math.max(0, Math.min(1, vol)) : 0.85;
    state.desiredVolume = clamped;
    if (state.instance) {
      state.instance.volume = clamped;
    }
  }

  async function applySinkId(deviceId) {
    state.desiredSinkId = deviceId || "";
    const el = getMediaElement();
    if (!el || typeof el.setSinkId !== "function") return false;
    await el.setSinkId(state.desiredSinkId);
    return true;
  }

  function tryAttachWebAudioEq() {
    if (state.eqContext) {
      return { drm_blocked: false, detail: "Web Audio 10-band EQ active." };
    }
    if (state.eqDrmBlocked) {
      return {
        drm_blocked: true,
        detail: "Equalizer gains saved, but Web Audio EQ is disabled by Widevine EME DRM on this stream."
      };
    }
    const mediaEl = getMediaElement();
    if (!mediaEl) {
      return {
        drm_blocked: false,
        detail: "Equalizer gains saved; waiting for active audio element."
      };
    }
    if (mediaEl.mediaKeys) {
      state.eqDrmBlocked = true;
      return {
        drm_blocked: true,
        detail: "Widevine EME mediaKeys active; Web Audio createMediaElementSource blocked by DRM."
      };
    }
    try {
      const AudioCtx = window.AudioContext || window.webkitAudioContext;
      const ctx = new AudioCtx();
      const source = ctx.createMediaElementSource(mediaEl);
      const filters = EQ_FREQS.map((freq, idx) => {
        const f = ctx.createBiquadFilter();
        f.type = idx === 0 ? "lowshelf" : idx === EQ_FREQS.length - 1 ? "highshelf" : "peaking";
        f.frequency.value = freq;
        f.Q.value = 1.4;
        f.gain.value = state.eqGains[idx] || 0;
        return f;
      });
      let node = source;
      for (const f of filters) {
        node.connect(f);
        node = f;
      }
      node.connect(ctx.destination);
      state.eqContext = ctx;
      state.eqFilters = filters;
      return { drm_blocked: false, detail: "Web Audio 10-band EQ active." };
    } catch (err) {
      state.eqDrmBlocked = true;
      return {
        drm_blocked: true,
        detail: `Web Audio EQ blocked: ${errMessage(err)}`
      };
    }
  }

  function applyEqGains(gains) {
    if (Array.isArray(gains)) {
      for (let i = 0; i < 10; i++) {
        const raw = gains[i];
        const clamped = Number.isFinite(raw) ? Math.max(-12, Math.min(12, raw)) : 0;
        state.eqGains[i] = clamped;
        if (!state.eqDrmBlocked && state.eqFilters[i]) {
          state.eqFilters[i].gain.value = clamped;
        }
      }
    }
    return tryAttachWebAudioEq();
  }

  function applyPreferencesOnPlayback() {
    applyBitrate(state.desiredHighBitrate);
    applyVolume(state.desiredVolume);
    applyRepeat(state.desiredRepeat);
    const eqStatus = tryAttachWebAudioEq();
    if (eqStatus.drm_blocked) {
      emit({ type: "eqStatus", drm_blocked: eqStatus.drm_blocked, detail: eqStatus.detail });
    }
    if (state.desiredSinkId) {
      applySinkId(state.desiredSinkId).catch(() => {});
    }
  }

  function attachInstanceListeners(mk) {
    mk.addEventListener("nowPlayingItemDidChange", (event) => {
      const item = (event && event.item) || mk.nowPlayingItem;
      const playParams = item && item.attributes && item.attributes.playParams;
      const itemId = item && item.id
        ? String(item.id)
        : (playParams && playParams.id ? String(playParams.id) : null);
      emit({
        type: "nowPlayingChanged",
        item_id: itemId,
        duration_secs: getDurationSecs()
      });
    });

    mk.addEventListener("playbackStateDidChange", () => {
      const playing = Boolean(mk.isPlaying);
      if (playing) {
        startPositionTicker();
      } else {
        stopPositionTicker();
      }
      emit({
        type: "playbackStateChanged",
        is_playing: playing,
        position_secs: getPreciseTime(),
        duration_secs: getDurationSecs()
      });
    });

    mk.addEventListener("mediaPlaybackError", (event) => {
      emit({
        type: "error",
        code: "MEDIA_PLAYBACK_ERROR",
        message: errMessage(event && event.error ? event.error : event)
      });
    });
  }

  function resolveCatalogCandidate(item) {
    if (!item) return null;
    if (item.catalogId && !item.catalogId.startsWith("i.") && !item.catalogId.startsWith("l.")) {
      return item.catalogId;
    }
    const ppId = item.playParams && item.playParams.id;
    const primary = ppId || item.id;
    if (primary && !primary.startsWith("i.") && !primary.startsWith("l.")) {
      return primary;
    }
    return state.resolvedCatalogIds.get(item.id) || (ppId ? state.resolvedCatalogIds.get(ppId) : null) || null;
  }

  async function searchCatalogEquivalent(item) {
    const term = `${item.title || ""} ${item.artist || ""}`.trim();
    if (!term) return null;
    const sf = encodeURIComponent(state.storefront || "us");
    const url = `http://127.0.0.1:${state.proxyPort}/amp-proxy/v1/catalog/${sf}/search?term=${encodeURIComponent(term)}&types=songs&limit=5`;
    const headers = {
      Authorization: `Bearer ${state.developerToken}`
    };
    if (state.mediaUserToken) {
      headers["Music-User-Token"] = state.mediaUserToken;
    }
    const resp = await fetch(url, { headers });
    if (!resp.ok) return null;
    const json = await resp.json();
    const candidates = (json && json.results && json.results.songs && json.results.songs.data) || [];
    const titleLower = String(item.title || "").toLowerCase();
    const artistLower = String(item.artist || "").toLowerCase();
    const best =
      candidates.find((c) => {
        const name = String((c.attributes && c.attributes.name) || "").toLowerCase();
        const artistName = String((c.attributes && c.attributes.artistName) || "").toLowerCase();
        return name === titleLower && (!artistLower || artistName.includes(artistLower));
      }) || candidates[0];
    if (best && best.id) {
      const resolved = String(best.id);
      if (state.resolvedCatalogIds.size >= 200) {
        const oldest = state.resolvedCatalogIds.keys().next().value;
        if (oldest !== undefined) state.resolvedCatalogIds.delete(oldest);
      }
      state.resolvedCatalogIds.set(item.id, resolved);
      if (item.playParams && item.playParams.id) {
        state.resolvedCatalogIds.set(item.playParams.id, resolved);
      }
      return resolved;
    }
    return null;
  }

  async function setQueueAndPlayInternal(items, startIndex, reqSeq) {
    if (reqSeq !== state.latestReqSeq) return;
    if (!state.instance) {
      throw new Error("MusicKit worker is not initialized yet.");
    }
    if (!Array.isArray(items) || items.length === 0) return;

    const idx = Math.max(0, Math.min(Number(startIndex) || 0, items.length - 1));
    const ordered = items.slice(idx);
    const first = ordered[0];
    const isStation =
      first.kind === "stations" ||
      (first.playParams && first.playParams.kind === "radioStation");

    if (isStation) {
      const stationId = (first.playParams && first.playParams.id) || first.id;
      await state.instance.setQueue({ station: stationId, startPlaying: false });
      if (reqSeq !== state.latestReqSeq) return;
      await state.instance.play();
      if (reqSeq !== state.latestReqSeq) return;
      applyPreferencesOnPlayback();
      return;
    }

    // Try batch catalog queue when all leading items have catalog IDs (up to 15).
    const songIds = [];
    for (const item of ordered.slice(0, 15)) {
      const st = item.kind === "stations" || (item.playParams && item.playParams.kind === "radioStation");
      const cid = resolveCatalogCandidate(item);
      if (st || !cid) break;
      songIds.push(cid);
    }

    if (songIds.length > 0 && songIds.length === Math.min(ordered.length, 15)) {
      try {
        await state.instance.setQueue({ songs: songIds, startWith: 0, startPlaying: false });
        if (reqSeq !== state.latestReqSeq) return;
        await state.instance.play();
        if (reqSeq !== state.latestReqSeq) return;
        applyPreferencesOnPlayback();
        return;
      } catch (err) {
        if (reqSeq !== state.latestReqSeq) return;
        const msg = errMessage(err);
        if (!msg.includes("CONTENT_EQUIVALENT") && !msg.includes("NOT_FOUND") && !msg.includes("404")) {
          throw err;
        }
      }
    }

    // Single-item queue with library-songs + catalog-equivalent search fallback.
    const catalogCandidate = resolveCatalogCandidate(first);
    const primaryId = (first.playParams && first.playParams.id) || first.libraryId || first.id;
    try {
      if (catalogCandidate) {
        const isVideo =
          first.kind === "musicVideos" ||
          first.kind === "music-videos" ||
          first.kind === "library-music-videos";
        if (isVideo) {
          await state.instance.setQueue({
            items: [{ id: catalogCandidate, type: "music-videos" }],
            startPlaying: false
          });
        } else {
          await state.instance.setQueue({ song: catalogCandidate, startPlaying: false });
        }
      } else {
        await state.instance.setQueue({
          items: [
            {
              id: primaryId,
              type: first.kind || "library-songs",
              attributes: { playParams: first.playParams || undefined }
            }
          ],
          startPlaying: false
        });
      }
    } catch (err) {
      if (reqSeq !== state.latestReqSeq) return;
      const msg = errMessage(err);
      if (msg.includes("CONTENT_EQUIVALENT") || msg.includes("NOT_FOUND") || msg.includes("404")) {
        const resolved = await searchCatalogEquivalent(first);
        if (reqSeq !== state.latestReqSeq) return;
        if (resolved) {
          await state.instance.setQueue({ song: resolved, startPlaying: false });
        } else {
          throw err;
        }
      } else {
        throw err;
      }
    }

    if (reqSeq !== state.latestReqSeq) return;
    await state.instance.play();
    if (reqSeq !== state.latestReqSeq) return;
    applyPreferencesOnPlayback();
  }

  function enqueueOp(fn) {
    const run = state.opChain.then(fn, fn);
    state.opChain = run.then(
      () => undefined,
      () => undefined
    );
    return run;
  }

  async function handleCommand(cmd) {
    if (!cmd || typeof cmd !== "object") return;
    switch (cmd.type) {
      case "initialize": {
        state.developerToken = cmd.developer_token;
        state.mediaUserToken = cmd.media_user_token || null;
        state.storefront = (cmd.storefront || "us").toLowerCase();
        if (cmd.proxy_port) {
          state.proxyPort = Number(cmd.proxy_port);
        }
        ensureFetchInterceptor();

        const widevine = await checkWidevine();
        if (!widevine.widevine_supported) {
          emit({
            type: "ready",
            widevine_supported: false,
            detail: widevine.detail
          });
          return;
        }

        const teamId = extractJwtTeamId(state.developerToken);
        if (teamId && typeof localStorage !== "undefined") {
          const prefix = `music.${teamId}`;
          if (state.mediaUserToken) {
            localStorage.setItem(`${prefix}.media-user-token`, state.mediaUserToken);
            localStorage.setItem(`${prefix}.itua`, state.storefront);
          } else {
            localStorage.removeItem(`${prefix}.media-user-token`);
            localStorage.removeItem(`${prefix}.itua`);
          }
        }

        await loadMusicKitScript();
        if (!window.MusicKit) {
          throw new Error("MusicKit global unavailable after script load");
        }

        const mk = await window.MusicKit.configure({
          developerToken: state.developerToken,
          app: { name: "Sonora", build: "0.2.0" },
          storefrontId: state.storefront,
          suppressErrorDialog: true,
          musicUserToken: state.mediaUserToken || undefined,
          precache: true
        });
        if (state.mediaUserToken) {
          mk.musicUserToken = state.mediaUserToken;
        }
        try {
          mk.storefrontId = state.storefront;
        } catch {
          // ignore if read-only
        }
        state.instance = mk;
        attachInstanceListeners(mk);
        applyVolume(state.desiredVolume);
        applyRepeat(state.desiredRepeat);
        applyBitrate(state.desiredHighBitrate);
        emit({
          type: "ready",
          widevine_supported: true,
          detail: widevine.detail
        });
        break;
      }
      case "setQueueAndPlay": {
        const seq = ++state.latestReqSeq;
        await enqueueOp(() => setQueueAndPlayInternal(cmd.items || [], cmd.start_index || 0, seq));
        break;
      }
      case "play": {
        if (state.instance) await state.instance.play();
        break;
      }
      case "pause": {
        if (state.instance) await state.instance.pause();
        break;
      }
      case "stop": {
        ++state.latestReqSeq;
        stopPositionTicker();
        if (state.instance) await state.instance.stop();
        break;
      }
      case "seek": {
        if (state.instance) {
          await state.instance.seekToTime(Math.max(0, Number(cmd.secs) || 0));
          emit({
            type: "positionTick",
            position_secs: getPreciseTime(),
            duration_secs: getDurationSecs()
          });
        }
        break;
      }
      case "skipNext": {
        if (state.instance) await state.instance.skipToNextItem();
        break;
      }
      case "skipPrevious": {
        if (state.instance) await state.instance.skipToPreviousItem();
        break;
      }
      case "setVolume": {
        applyVolume(cmd.volume);
        break;
      }
      case "setRepeat": {
        applyRepeat(cmd.mode);
        break;
      }
      case "setBitrate": {
        applyBitrate(cmd.high);
        break;
      }
      case "listOutputDevices": {
        let devices = [];
        if (typeof navigator !== "undefined" && navigator.mediaDevices && navigator.mediaDevices.enumerateDevices) {
          const all = await navigator.mediaDevices.enumerateDevices();
          devices = all
            .filter((d) => d.kind === "audiooutput")
            .map((d, idx) => ({
              deviceId: d.deviceId,
              label: d.label || (d.deviceId === "default" ? "System Default" : `Output Device ${idx + 1}`),
              isDefault: d.deviceId === "default" || idx === 0
            }));
        }
        emit({ type: "outputDevices", devices });
        break;
      }
      case "setOutputDevice": {
        const ok = await applySinkId(cmd.device_id);
        if (!ok) {
          emit({
            type: "error",
            code: "SET_OUTPUT_DEVICE_UNSUPPORTED",
            message: "HTMLMediaElement.setSinkId unavailable or no active media element."
          });
        }
        break;
      }
      case "setEqGains": {
        const status = applyEqGains(cmd.gains);
        emit({ type: "eqStatus", drm_blocked: status.drm_blocked, detail: status.detail });
        break;
      }
      case "shutdown": {
        ++state.latestReqSeq;
        stopPositionTicker();
        if (state.instance) {
          try { await state.instance.stop(); } catch {}
        }
        break;
      }
      default:
        emit({
          type: "error",
          code: "UNKNOWN_COMMAND",
          message: `Unknown DrmCommand type: ${String(cmd.type)}`
        });
    }
  }

  window.__sonoraReceiveCommand = (raw) => {
    const cmd = typeof raw === "string" ? JSON.parse(raw) : raw;
    handleCommand(cmd).catch((err) => {
      emit({
        type: "error",
        code: (cmd && cmd.type) ? `CMD_${String(cmd.type).toUpperCase()}` : "COMMAND_FAILED",
        message: errMessage(err)
      });
    });
  };

  if (window.chrome && window.chrome.webview && typeof window.chrome.webview.addEventListener === "function") {
    window.chrome.webview.addEventListener("message", (event) => {
      window.__sonoraReceiveCommand(event.data);
    });
  }
})();
</script>
</body>
</html>
"#;
