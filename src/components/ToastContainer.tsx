import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AnimatePresence, motion } from "framer-motion";
import {
  Bug,
  Check,
  CheckCircle,
  Copy,
  Info,
  WarningCircle,
  X,
} from "@phosphor-icons/react";
import { buildBugReportUrl, formatDiagnosticReport } from "../lib/diagnostics";
import { api } from "../lib/tauri";
import { useUiStore } from "../stores/uiStore";

export function ToastContainer() {
  const { toasts, dismissToast } = useUiStore();
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const handleCopyLog = async (id: string, title: string, detail?: string) => {
    let version = "0.1.0";
    try {
      version = (await api.getAppVersion()) || "0.1.0";
    } catch {
      // ignore outside Tauri
    }
    const text = formatDiagnosticReport({ title, detail }, version);
    try {
      await navigator.clipboard?.writeText(text);
    } catch {
      // ignore clipboard restrictions
    }
    setCopiedId(id);
    window.setTimeout(() => {
      setCopiedId((prev) => (prev === id ? null : prev));
    }, 2000);
  };

  const handleReportBug = async (title: string, detail?: string) => {
    let version = "0.1.0";
    try {
      version = (await api.getAppVersion()) || "0.1.0";
    } catch {
      // ignore outside Tauri
    }
    const url = buildBugReportUrl(title, detail, version);
    try {
      await openUrl(url);
    } catch {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  };

  return (
    <div
      aria-live="polite"
      className="pointer-events-none fixed right-5 top-16 z-50 flex w-88 max-w-[calc(100vw-2.5rem)] flex-col gap-2"
    >
      <AnimatePresence>
        {toasts.map((toast) => (
          <motion.div
            key={toast.id}
            initial={{ opacity: 0, y: -12, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -8, scale: 0.96 }}
            transition={{ duration: 0.35, ease: [0.32, 0.72, 0, 1] }}
            className="pointer-events-auto flex items-start gap-2.5 rounded-2xl border border-black/10 dark:border-white/10 bg-white/90 dark:bg-zinc-900/95 backdrop-blur-2xl p-3.5 shadow-xl"
          >
            {toast.type === "success" && (
              <CheckCircle weight="fill" className="mt-0.5 h-4 w-4 shrink-0 text-emerald-500" />
            )}
            {toast.type === "error" && (
              <WarningCircle weight="fill" className="mt-0.5 h-4 w-4 shrink-0 text-rose-500" />
            )}
            {toast.type === "info" && (
              <Info weight="fill" className="mt-0.5 h-4 w-4 shrink-0 text-sky-500" />
            )}
            <div className="min-w-0 flex-1">
              <p className="text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                {toast.title}
              </p>
              {toast.detail && (
                <p className="mt-0.5 line-clamp-3 text-[11px] text-zinc-600 dark:text-zinc-400 break-words">
                  {toast.detail}
                </p>
              )}

              {toast.action && (
                <div className="mt-2">
                  <button
                    type="button"
                    onClick={() => {
                      toast.action?.onClick();
                      dismissToast(toast.id);
                    }}
                    className="inline-flex items-center gap-1 rounded-full bg-accent px-2.5 py-1 text-[10px] font-semibold text-white hover:brightness-110 transition-all"
                  >
                    {toast.action.label}
                  </button>
                </div>
              )}

              {toast.type === "error" && (
                <div className="mt-2 space-y-1.5 border-t border-black/5 dark:border-white/10 pt-2">
                  <p className="text-[10px] text-zinc-500 dark:text-zinc-400">
                    Keeps failing? Copy log &amp; report a bug on GitHub.
                  </p>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() => void handleCopyLog(toast.id, toast.title, toast.detail)}
                      className="inline-flex items-center gap-1 rounded-full border border-black/10 dark:border-white/15 bg-black/[0.04] dark:bg-white/[0.06] px-2 py-0.5 text-[10px] font-semibold text-zinc-700 dark:text-zinc-200 hover:bg-black/10 dark:hover:bg-white/15"
                    >
                      {copiedId === toast.id ? (
                        <Check weight="bold" className="h-3 w-3 text-emerald-500" />
                      ) : (
                        <Copy weight="light" className="h-3 w-3" />
                      )}
                      <span>{copiedId === toast.id ? "Copied" : "Copy Log"}</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => void handleReportBug(toast.title, toast.detail)}
                      className="inline-flex items-center gap-1 rounded-full border border-rose-500/30 bg-rose-500/10 px-2 py-0.5 text-[10px] font-semibold text-rose-600 dark:text-rose-300 hover:bg-rose-500/20"
                    >
                      <Bug weight="bold" className="h-3 w-3" />
                      <span>Report Bug</span>
                    </button>
                  </div>
                </div>
              )}
            </div>
            <button
              type="button"
              aria-label="Dismiss notification"
              onClick={() => dismissToast(toast.id)}
              className="rounded-md p-0.5 text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200"
            >
              <X weight="light" className="h-3.5 w-3.5" />
            </button>
          </motion.div>
        ))}
      </AnimatePresence>
    </div>
  );
}
