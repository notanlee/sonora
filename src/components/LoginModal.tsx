import { useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { X, SignIn, Key } from "@phosphor-icons/react";
import { useUiStore } from "../stores/uiStore";
import { useAuthStore } from "../stores/authStore";

export function LoginModal() {
  const { isLoginModalOpen, setLoginModalOpen, addToast } = useUiStore();
  const { openLogin, submitManualToken } = useAuthStore();
  const [manualToken, setManualToken] = useState("");
  const [submitting, setSubmitting] = useState(false);

  const handleManualSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!manualToken.trim()) return;
    setSubmitting(true);
    try {
      await submitManualToken(manualToken.trim());
      setManualToken("");
      setLoginModalOpen(false);
    } catch (err) {
      addToast({ type: "error", title: "Invalid token", detail: String(err) });
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <AnimatePresence>
      {isLoginModalOpen && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 backdrop-blur-md p-4"
        >
          <motion.div
            initial={{ scale: 0.95, y: 12, opacity: 0 }}
            animate={{ scale: 1, y: 0, opacity: 1 }}
            exit={{ scale: 0.96, y: 8, opacity: 0 }}
            transition={{ duration: 0.35, ease: [0.32, 0.72, 0, 1] }}
            className="bezel-shell w-full max-w-md shadow-2xl"
          >
            <div className="bezel-core p-6 space-y-5">
              <div className="flex items-center justify-between">
                <div>
                  <h2 className="font-display text-lg font-bold text-zinc-900 dark:text-zinc-50">
                    Sign in to Apple Music
                  </h2>
                  <p className="text-xs text-zinc-500">
                    Stored securely in Windows Credential Manager
                  </p>
                </div>
                <button
                  type="button"
                  aria-label="Close sign in dialog"
                  onClick={() => setLoginModalOpen(false)}
                  className="rounded-lg p-1.5 text-zinc-500 hover:bg-black/5 dark:hover:bg-white/10"
                >
                  <X weight="light" className="h-4 w-4" />
                </button>
              </div>

              <button
                type="button"
                onClick={async () => {
                  await openLogin();
                  setLoginModalOpen(false);
                }}
                className="group flex w-full items-center justify-between rounded-full bg-accent px-5 py-3 text-sm font-semibold text-white shadow-lg transition-transform active:scale-[0.98]"
              >
                <span>Open Apple ID Sign-In Window</span>
                <span className="flex h-7 w-7 items-center justify-center rounded-full bg-white/20 transition-transform group-hover:translate-x-0.5">
                  <SignIn weight="light" className="h-4 w-4" />
                </span>
              </button>

              <div className="relative py-1">
                <div className="absolute inset-0 flex items-center">
                  <div className="w-full border-t border-black/10 dark:border-white/10" />
                </div>
                <div className="relative flex justify-center">
                  <span className="bg-white dark:bg-zinc-900 px-3 text-[10px] uppercase tracking-widest text-zinc-500">
                    Or paste media-user-token
                  </span>
                </div>
              </div>

              <form onSubmit={handleManualSubmit} className="space-y-3">
                <div className="flex items-center gap-2 rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-white/[0.04] px-3 py-2">
                  <Key weight="light" className="h-4 w-4 text-zinc-500 shrink-0" />
                  <input
                    type="password"
                    value={manualToken}
                    onChange={(e) => setManualToken(e.target.value)}
                    placeholder="Paste media-user-token cookie value…"
                    aria-label="Manual media-user-token"
                    className="w-full bg-transparent font-mono text-xs text-zinc-900 dark:text-zinc-100 placeholder:text-zinc-500 focus:outline-none"
                  />
                </div>
                <button
                  type="submit"
                  disabled={submitting || !manualToken.trim()}
                  className="w-full rounded-xl border border-black/10 dark:border-white/10 py-2 text-xs font-semibold text-zinc-800 dark:text-zinc-200 hover:bg-black/5 dark:hover:bg-white/10 disabled:opacity-40"
                >
                  {submitting ? "Saving…" : "Save Manual Token"}
                </button>
              </form>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
