import { create } from "zustand";
import { api } from "../lib/tauri";
import { musicKit } from "../lib/musickit";
import type { AuthStatus } from "../types/apple";
import { useUiStore } from "./uiStore";

interface AuthState {
  status: AuthStatus;
  musicKitReady: boolean;
  initializing: boolean;
  initAuth: () => Promise<void>;
  refreshStatus: () => Promise<void>;
  openLogin: () => Promise<void>;
  submitManualToken: (token: string) => Promise<void>;
  signOut: () => Promise<void>;
}

export const useAuthStore = create<AuthState>((set, get) => ({
  status: {
    hasDeveloperToken: false,
    developerTokenExp: null,
    developerTokenIss: null,
    isSignedIn: false,
    storefront: "us",
  },
  musicKitReady: false,
  initializing: true,

  initAuth: async () => {
    set({ initializing: true });
    try {
      const status = await api.getAuthStatus();
      set({ status });

      try {
        const creds = await api.getMusicKitCredentials();
        await musicKit.initialize(
          creds.developerToken,
          creds.mediaUserToken,
          creds.storefront,
          creds.proxyPort
        );
        set({ musicKitReady: true });
      } catch (mkErr) {
        console.warn("MusicKit initialization deferred:", mkErr);
      }
    } catch (err) {
      useUiStore.getState().addToast({
        type: "error",
        title: "Authentication init failed",
        detail: String(err),
      });
    } finally {
      set({ initializing: false });
    }
  },

  refreshStatus: async () => {
    const status = await api.getAuthStatus();
    set({ status });
    try {
      const creds = await api.getMusicKitCredentials();
      await musicKit.initialize(
        creds.developerToken,
        creds.mediaUserToken,
        creds.storefront,
        creds.proxyPort
      );
      set({ musicKitReady: true });
    } catch {
      // ignore if offline
    }
  },

  openLogin: async () => {
    try {
      await api.openLoginWindow();
    } catch (err) {
      useUiStore.getState().addToast({
        type: "error",
        title: "Could not open Apple ID login",
        detail: String(err),
      });
    }
  },

  submitManualToken: async (token: string) => {
    const status = await api.setManualMediaUserToken(token);
    set({ status });
    await get().refreshStatus();
    useUiStore.getState().addToast({
      type: "success",
      title: "Signed in to Apple Music",
      detail: `Storefront: ${status.storefront.toUpperCase()}`,
    });
  },

  signOut: async () => {
    musicKit.clearStoredAuth();
    await api.signOut();
    const status = await api.getAuthStatus();
    set({ status, musicKitReady: false });
    useUiStore.getState().addToast({
      type: "info",
      title: "Signed out of Apple Music",
    });
  },
}));
