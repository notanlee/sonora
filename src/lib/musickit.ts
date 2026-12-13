import type { QueueTrack, StreamingQuality } from "../types/apple";
import { api } from "./tauri";
import { useSettingsStore } from "../stores/settingsStore";

declare global {
  interface Window {
    MusicKit?: {
      PlaybackBitrate?: {
        HIGH?: number;
        STANDARD?: number;
      };
      configure: (config: {
        developerToken: string;
        app: { name: string; build: string };
        storefrontId?: string;
        suppressErrorDialog?: boolean;
        musicUserToken?: string;
        precache?: boolean;
      }) => Promise<MusicKitInstance>;
      getInstance: () => MusicKitInstance;
    };
  }
}

export interface MusicKitInstance {
  musicUserToken?: string;
  storefrontId?: string;
  isAuthorized: boolean;
  volume: number;
  bitrate?: number;
  mute?: () => void;
  unmute?: () => void;
  repeatMode: number;
  shuffleMode: number;
  currentPlaybackTime: number;
  currentPlaybackDuration: number;
  isPlaying: boolean;
  nowPlayingItem?: {
    id: string;
    title?: string;
    artistName?: string;
    albumName?: string;
    attributes?: Record<string, unknown>;
  };
  setQueue: (opts: Record<string, unknown>) => Promise<unknown>;
  play: () => Promise<void>;
  pause: () => Promise<void>;
  stop: () => Promise<void>;
  skipToNextItem: () => Promise<void>;
  skipToPreviousItem: () => Promise<void>;
  seekToTime: (timeSecs: number) => Promise<void>;
  authorize: () => Promise<string>;
  unauthorize: () => Promise<void>;
  addEventListener: (event: string, cb: (...args: unknown[]) => void) => void;
  removeEventListener: (event: string, cb: (...args: unknown[]) => void) => void;
}

export interface WidevineStatus {
  supported: boolean;
  detail: string;
}

const MUSICKIT_CDN_URL = "https://js-cdn.music.apple.com/musickit/v3/musickit.js";

function extractJwtTeamId(developerToken: string): string | null {
  try {
    const parts = developerToken.split(".");
    if (parts.length < 2) return null;
    const b64 = parts[1].replace(/-/g, "+").replace(/_/g, "/");
    const padded = b64 + "=".repeat((4 - (b64.length % 4)) % 4);
    const payload = JSON.parse(atob(padded)) as { iss?: string };
    return payload.iss ? payload.iss.toLowerCase() : null;
  } catch {
    return null;
  }
}

class MusicKitBridge {
  private instance: MusicKitInstance | null = null;
  private loadingPromise: Promise<void> | null = null;
  private eqContext: AudioContext | null = null;
  private eqFilters: BiquadFilterNode[] = [];
  private eqGains: number[] = new Array(10).fill(0);
  private eqDrmBlocked = false;
  private mediaUserToken: string | null = null;
  private proxyPort: number | null = null;
  private fetchPatched = false;
  private loadedQueueIds: string[] = [];
  private loadedQueueIndex = -1;

  private rewriteAppleUrl(url: string): string {
    if (!this.proxyPort) return url;
    const base = `http://127.0.0.1:${this.proxyPort}`;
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

  private ensureFetchAuthInterceptor() {
    if (this.fetchPatched || typeof window === "undefined") return;
    this.fetchPatched = true;
    const origFetch = window.fetch.bind(window);
    window.fetch = async (input: RequestInfo | URL, init?: RequestInit) => {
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

      const targetUrl = this.rewriteAppleUrl(origUrl);
      const headers = new Headers(
        init?.headers || (input instanceof Request ? input.headers : undefined)
      );
      if (this.mediaUserToken && !headers.has("Music-User-Token")) {
        headers.set("Music-User-Token", this.mediaUserToken);
      }

      if (input instanceof Request && targetUrl !== origUrl) {
        const method = init?.method || input.method || "GET";
        let body = init?.body;
        if (body === undefined && method !== "GET" && method !== "HEAD") {
          body = await input.clone().arrayBuffer();
        }
        return origFetch(targetUrl, {
          ...init,
          method,
          headers,
          body,
        });
      }

      return origFetch(targetUrl, { ...init, headers });
    };
  }

  async checkWidevineSupport(): Promise<WidevineStatus> {
    if (typeof navigator === "undefined" || !navigator.requestMediaKeySystemAccess) {
      return {
        supported: false,
        detail: "Encrypted Media Extensions (EME) API unavailable in this WebView2 context.",
      };
    }
    try {
      await navigator.requestMediaKeySystemAccess("com.widevine.alpha", [
        {
          initDataTypes: ["cenc"],
          audioCapabilities: [
            { contentType: 'audio/mp4;codecs="mp4a.40.2"', robustness: "SW_SECURE_CRYPTO" },
          ],
        },
      ]);
      return {
        supported: true,
        detail: "Widevine CDM (com.widevine.alpha) active in WebView2.",
      };
    } catch (err) {
      return {
        supported: false,
        detail: `Widevine CDM unavailable: ${err instanceof Error ? err.message : String(err)}`,
      };
    }
  }

  private loadScript(): Promise<void> {
    if (window.MusicKit) return Promise.resolve();
    if (this.loadingPromise) return this.loadingPromise;

    this.loadingPromise = new Promise((resolve, reject) => {
      const existing = document.querySelector(`script[src="${MUSICKIT_CDN_URL}"]`);
      if (existing) {
        existing.addEventListener("load", () => resolve());
        existing.addEventListener("error", () =>
          reject(new Error("Failed to load MusicKit JS v3 script"))
        );
        return;
      }

      const script = document.createElement("script");
      script.src = MUSICKIT_CDN_URL;
      script.async = true;
      script.crossOrigin = "anonymous";
      script.onload = () => resolve();
      script.onerror = () => reject(new Error("Failed to load MusicKit JS v3 from Apple CDN"));
      document.head.appendChild(script);
    });

    return this.loadingPromise;
  }

  async initialize(
    developerToken: string,
    mediaUserToken: string | null,
    storefront: string,
    proxyPort?: number | null
  ): Promise<MusicKitInstance> {
    const sf = (storefront || "us").toLowerCase();
    this.mediaUserToken = mediaUserToken;
    this.proxyPort = proxyPort ?? this.proxyPort;
    this.ensureFetchAuthInterceptor();

    // Seed StoreKit v3 localStorage keys before configure() so storefrontCountryCode matches storefrontId
    const teamId = extractJwtTeamId(developerToken);
    if (teamId && typeof localStorage !== "undefined") {
      const prefix = `music.${teamId}`;
      if (mediaUserToken) {
        localStorage.setItem(`${prefix}.media-user-token`, mediaUserToken);
        localStorage.setItem(`${prefix}.itua`, sf);
      } else {
        localStorage.removeItem(`${prefix}.media-user-token`);
        localStorage.removeItem(`${prefix}.itua`);
      }
    }

    await this.loadScript();
    if (!window.MusicKit) {
      throw new Error("MusicKit global not available after script load");
    }

    const mk = await window.MusicKit.configure({
      developerToken,
      app: { name: "Sonora", build: "0.1.0" },
      storefrontId: sf,
      suppressErrorDialog: true,
      musicUserToken: mediaUserToken || undefined,
      precache: true,
    });

    if (mediaUserToken) {
      mk.musicUserToken = mediaUserToken;
    }
    try {
      mk.storefrontId = sf;
    } catch {
      // ignore if read-only on instance
    }

    this.instance = mk;

    // Apply persisted audio preferences upon initialization
    const settings = useSettingsStore.getState().settings;
    this.setStreamingQuality(settings.streamingQuality);
    this.setEqGains(settings.eqGains);
    if (settings.audioOutputDeviceId) {
      void this.applySavedOutputDevice(settings.audioOutputDeviceId);
    }

    return mk;
  }

  clearStoredAuth() {
    this.mediaUserToken = null;
    if (typeof localStorage !== "undefined") {
      for (const key of Object.keys(localStorage)) {
        if (
          key.startsWith("music.") &&
          (key.endsWith(".media-user-token") || key.endsWith(".itua"))
        ) {
          localStorage.removeItem(key);
        }
      }
    }
    if (this.instance) {
      this.instance.musicUserToken = undefined;
    }
  }

  getInstance(): MusicKitInstance | null {
    return this.instance;
  }

  getPrecisePlaybackTime(): number {
    if (typeof document !== "undefined") {
      const applePlayer = document.getElementById("apple-music-player") as HTMLMediaElement | null;
      if (applePlayer && Number.isFinite(applePlayer.currentTime) && !applePlayer.muted) {
        return applePlayer.currentTime;
      }
      const mediaEls = document.querySelectorAll<HTMLMediaElement>("audio, video");
      for (const el of mediaEls) {
        if (!el.muted && !el.paused && Number.isFinite(el.currentTime) && el.currentTime > 0) {
          return el.currentTime;
        }
      }
    }
    return this.instance?.currentPlaybackTime ?? 0;
  }

  invalidatePreloadedQueue() {
    this.loadedQueueIds = [];
    this.loadedQueueIndex = -1;
  }

  private resolveCatalogId(track: QueueTrack): string | null {
    if (track.catalogId && !track.catalogId.startsWith("i.") && !track.catalogId.startsWith("l.")) {
      return track.catalogId;
    }
    const id = track.playParams?.id || track.id;
    if (id && !id.startsWith("i.") && !id.startsWith("l.")) {
      return id;
    }
    return null;
  }

  async skipToPreloadedNext(expectedTrack: QueueTrack): Promise<boolean> {
    if (!this.instance) return false;
    const expectedId = this.resolveCatalogId(expectedTrack);
    if (
      expectedId &&
      this.loadedQueueIndex >= 0 &&
      this.loadedQueueIds[this.loadedQueueIndex + 1] === expectedId
    ) {
      try {
        await this.instance.skipToNextItem();
        await this.instance.play();
        this.loadedQueueIndex += 1;
        this.applyAudioPreferencesOnPlayback();
        return true;
      } catch {
        this.invalidatePreloadedQueue();
        return false;
      }
    }
    return false;
  }

  async skipToPreloadedPrevious(expectedTrack: QueueTrack): Promise<boolean> {
    if (!this.instance) return false;
    const expectedId = this.resolveCatalogId(expectedTrack);
    if (
      expectedId &&
      this.loadedQueueIndex > 0 &&
      this.loadedQueueIds[this.loadedQueueIndex - 1] === expectedId
    ) {
      try {
        await this.instance.skipToPreviousItem();
        await this.instance.play();
        this.loadedQueueIndex -= 1;
        this.applyAudioPreferencesOnPlayback();
        return true;
      } catch {
        this.invalidatePreloadedQueue();
        return false;
      }
    }
    return false;
  }

  async playQueue(tracks: QueueTrack[]): Promise<void> {
    if (!this.instance) {
      throw new Error("MusicKit is not initialized yet. Sign in or refresh token in Settings.");
    }
    if (tracks.length === 0) return;

    const first = tracks[0];
    const isStation = first.kind === "stations" || first.playParams?.kind === "radioStation";
    const firstCatalogId = this.resolveCatalogId(first);

    if (isStation || !firstCatalogId) {
      this.invalidatePreloadedQueue();
      await this.playTrack(first);
      return;
    }

    const songIds: string[] = [];
    for (const t of tracks.slice(0, 15)) {
      const tStation = t.kind === "stations" || t.playParams?.kind === "radioStation";
      const cid = this.resolveCatalogId(t);
      if (tStation || !cid) break;
      songIds.push(cid);
    }

    try {
      await this.instance.setQueue({
        songs: songIds,
        startWith: 0,
        startPlaying: true,
      });
      await this.instance.play();
      this.loadedQueueIds = songIds;
      this.loadedQueueIndex = 0;
      this.applyAudioPreferencesOnPlayback();
    } catch (err) {
      this.invalidatePreloadedQueue();
      const msg = err instanceof Error ? `${err.name} ${err.message}` : String(err);
      if (msg.includes("CONTENT_EQUIVALENT") || msg.includes("NOT_FOUND") || msg.includes("404")) {
        await this.playTrack(first);
        return;
      }
      throw err;
    }
  }

  async playTrack(track: QueueTrack): Promise<void> {
    if (!this.instance) {
      throw new Error("MusicKit is not initialized yet. Sign in or refresh token in Settings.");
    }

    const id = track.playParams?.id || track.id;
    const isStation = track.kind === "stations" || track.playParams?.kind === "radioStation";
    const catalogCandidate =
      track.catalogId && !track.catalogId.startsWith("i.") && !track.catalogId.startsWith("l.")
        ? track.catalogId
        : !id.startsWith("i.") && !id.startsWith("l.")
          ? id
          : null;

    const queueWithFallback = async () => {
      if (isStation) {
        await this.instance!.setQueue({ station: id });
        return;
      }

      try {
        if (catalogCandidate) {
          await this.instance!.setQueue({ song: catalogCandidate, startPlaying: true });
        } else {
          await this.instance!.setQueue({
            items: [
              {
                id,
                type: "library-songs",
                attributes: { playParams: track.playParams },
              },
            ],
            startPlaying: true,
          });
        }
      } catch (err) {
        const msg = err instanceof Error ? `${err.name} ${err.message}` : String(err);
        if (msg.includes("CONTENT_EQUIVALENT") || msg.includes("NOT_FOUND") || msg.includes("404")) {
          // Resolve equivalent catalog song in the user's active storefront
          const searchResp = await api.searchCatalog(
            `${track.title} ${track.artist}`,
            "songs",
            5
          );
          const candidates = searchResp.results?.songs?.data || [];
          const best =
            candidates.find(
              (c) =>
                (c.attributes?.name || "").toLowerCase() === track.title.toLowerCase() &&
                (c.attributes?.artistName || "")
                  .toLowerCase()
                  .includes(track.artist.toLowerCase())
            ) || candidates[0];

          if (best?.id) {
            await this.instance!.setQueue({ song: best.id, startPlaying: true });
            return;
          }
        }
        throw err;
      }
    };

    await queueWithFallback();
    await this.instance.play();
    this.applyAudioPreferencesOnPlayback();
  }

  async play() {
    if (!this.instance) return;
    await this.instance.play();
  }

  async pause() {
    if (!this.instance) return;
    await this.instance.pause();
  }

  async stop() {
    if (!this.instance) return;
    await this.instance.stop();
  }

  async seek(timeSecs: number) {
    if (!this.instance) return;
    await this.instance.seekToTime(Math.max(0, timeSecs));
  }

  setVolume(val: number) {
    if (this.instance) {
      this.instance.volume = Math.max(0, Math.min(1, val));
    }
  }

  setStreamingQuality(quality: StreamingQuality) {
    if (!this.instance) return;
    try {
      const bitrateEnum =
        typeof window !== "undefined" ? window.MusicKit?.PlaybackBitrate : undefined;
      const targetBitrate =
        quality === "standard"
          ? (bitrateEnum?.STANDARD ?? 64)
          : (bitrateEnum?.HIGH ?? 256);
      (this.instance as MusicKitInstance & { bitrate?: number }).bitrate = targetBitrate;
    } catch {
      // Ignore if bitrate property is read-only or unavailable on this MusicKit build
    }
  }

  async listOutputDevices(): Promise<MediaDeviceInfo[]> {
    if (typeof navigator === "undefined" || !navigator.mediaDevices?.enumerateDevices) return [];
    const devices = await navigator.mediaDevices.enumerateDevices();
    return devices.filter((d) => d.kind === "audiooutput");
  }

  async setOutputDevice(deviceId: string): Promise<boolean> {
    if (typeof document === "undefined") return false;
    const audioEl = document.querySelector("audio, video") as
      | (HTMLMediaElement & { setSinkId?: (id: string) => Promise<void> })
      | null;
    if (!audioEl || typeof audioEl.setSinkId !== "function") {
      return false;
    }
    await audioEl.setSinkId(deviceId);
    return true;
  }

  async applySavedOutputDevice(deviceId: string): Promise<boolean> {
    if (!deviceId) return false;
    try {
      return await this.setOutputDevice(deviceId);
    } catch {
      return false;
    }
  }

  isEqDrmBlocked(): boolean {
    return this.eqDrmBlocked;
  }

  getEqGains(): number[] {
    return [...this.eqGains];
  }

  setEqGains(gains: number[]) {
    if (!Array.isArray(gains)) return;
    for (let i = 0; i < 10; i++) {
      const raw = gains[i];
      const clamped = Number.isFinite(raw) ? Math.max(-12, Math.min(12, raw)) : 0;
      this.eqGains[i] = clamped;
      if (!this.eqDrmBlocked && this.eqFilters[i]) {
        this.eqFilters[i].gain.value = clamped;
      }
    }
  }

  setEqBand(index: number, gainDb: number) {
    if (index < 0 || index >= 10) return;
    const clamped = Number.isFinite(gainDb) ? Math.max(-12, Math.min(12, gainDb)) : 0;
    this.eqGains[index] = clamped;
    if (!this.eqDrmBlocked && this.eqFilters[index]) {
      this.eqFilters[index].gain.value = clamped;
    }
  }

  private applyAudioPreferencesOnPlayback() {
    const settings = useSettingsStore.getState().settings;
    this.setStreamingQuality(settings.streamingQuality);
    this.setEqGains(settings.eqGains);
    this.tryAttachWebAudioEq();
    if (settings.audioOutputDeviceId) {
      void this.applySavedOutputDevice(settings.audioOutputDeviceId);
    }
  }

  private tryAttachWebAudioEq() {
    if (this.eqContext || this.eqDrmBlocked) return;
    const mediaEl = document.querySelector("audio, video") as HTMLMediaElement | null;
    if (!mediaEl) return;

    // EME/Widevine encrypted streams cannot be tapped by createMediaElementSource without silence
    if ((mediaEl as HTMLMediaElement & { mediaKeys?: unknown }).mediaKeys) {
      this.eqDrmBlocked = true;
      return;
    }

    try {
      const ctx = new AudioContext();
      const source = ctx.createMediaElementSource(mediaEl);
      const freqs = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
      const filters = freqs.map((freq, idx) => {
        const f = ctx.createBiquadFilter();
        f.type = idx === 0 ? "lowshelf" : idx === freqs.length - 1 ? "highshelf" : "peaking";
        f.frequency.value = freq;
        f.Q.value = 1.4;
        f.gain.value = this.eqGains[idx] || 0;
        return f;
      });

      let node: AudioNode = source;
      for (const f of filters) {
        node.connect(f);
        node = f;
      }
      node.connect(ctx.destination);
      this.eqContext = ctx;
      this.eqFilters = filters;
    } catch {
      this.eqDrmBlocked = true;
    }
  }
}

export const musicKit = new MusicKitBridge();
