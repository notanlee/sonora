import { AnimatePresence, motion } from "framer-motion";
import { CheckCircle, Info, WarningCircle, X } from "@phosphor-icons/react";
import { useUiStore } from "../stores/uiStore";

export function ToastContainer() {
  const { toasts, dismissToast } = useUiStore();

  return (
    <div
      aria-live="polite"
      className="pointer-events-none fixed right-5 top-16 z-50 flex w-80 flex-col gap-2"
    >
      <AnimatePresence>
        {toasts.map((toast) => (
          <motion.div
            key={toast.id}
            initial={{ opacity: 0, y: -12, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -8, scale: 0.96 }}
            transition={{ duration: 0.35, ease: [0.32, 0.72, 0, 1] }}
            className="pointer-events-auto flex items-start gap-2.5 rounded-2xl border border-black/10 dark:border-white/10 bg-white/85 dark:bg-zinc-900/90 backdrop-blur-2xl p-3.5 shadow-xl"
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
                <p className="mt-0.5 line-clamp-2 text-[11px] text-zinc-600 dark:text-zinc-400">
                  {toast.detail}
                </p>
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
