import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { X, SpeakerHigh, Warning, Info } from "@phosphor-icons/react";
import { useUiStore } from "../stores/uiStore";
import { useSettingsStore } from "../stores/settingsStore";
import { musicKit, type WidevineStatus } from "../lib/musickit";

const BANDS = ["32", "64", "125", "250", "500", "1K", "2K", "4K", "8K", "16K"];

export const EQ_PRESETS: Array<{ id: string; label: string; gains: number[] }> = [
  { id: "flat", label: "Flat", gains: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
  { id: "bass", label: "Bass Boost", gains: [6, 5, 4, 2, 0, 0, 0, 0, 0, 0] },
  { id: "vocal", label: "Vocal", gains: [-2, -2, -1, 1, 4, 5, 4, 2, 0, -1] },
  { id: "acoustic", label: "Acoustic", gains: [4, 3, 2, 1, 2, 1, 2, 3, 4, 3] },
  { id: "electronic", label: "Electronic", gains: [5, 4, 2, 0, -2, 1, 2, 4, 5, 5] },
  { id: "treble", label: "Treble Boost", gains: [0, 0, 0, 0, 0, 1, 3, 5, 6, 6] },
];

export function EqualizerModal() {
  const { isEqOpen, setEqOpen, addToast } = useUiStore();
  const { settings, updateSettings } = useSettingsStore();
  const [devices, setDevices] = useState<MediaDeviceInfo[]>([]);
  const [widevine, setWidevine] = useState<WidevineStatus | null>(null);
  const drmBlocked = musicKit.isEqDrmBlocked();

  const gains =
    Array.isArray(settings.eqGains) && settings.eqGains.length === 10
      ? settings.eqGains
      : EQ_PRESETS[0].gains;
  const selectedDevice = settings.audioOutputDeviceId || "";

  useEffect(() => {
    if (!isEqOpen) return;
    musicKit.setEqGains(gains);
    musicKit.listOutputDevices().then(setDevices).catch(() => {});
    musicKit.checkWidevineSupport().then(setWidevine).catch(() => {});
  }, [isEqOpen]);

  const applyGains = (nextGains: number[]) => {
    musicKit.setEqGains(nextGains);
    void updateSettings({ eqGains: [...nextGains] }).catch(() => {});
  };

  const handleBandChange = (idx: number, val: number) => {
    const next = [...gains];
    next[idx] = val;
    musicKit.setEqBand(idx, val);
    void updateSettings({ eqGains: next }).catch(() => {});
  };

  const handleReset = () => {
    applyGains([...EQ_PRESETS[0].gains]);
  };

  const activePresetId =
    EQ_PRESETS.find((p) => p.gains.every((g, i) => g === gains[i]))?.id ?? "custom";

  return (
    <AnimatePresence>
      {isEqOpen && (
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
            transition={{ duration: 0.3, ease: [0.32, 0.72, 0, 1] }}
            className="bezel-shell w-full max-w-lg shadow-2xl"
          >
            <div className="bezel-core p-6 space-y-5">
              <div className="flex items-center justify-between">
                <div>
                  <h2 className="font-display text-lg font-bold">Audio & 10-Band Equalizer</h2>
                  <p className="text-xs text-zinc-500">Output device routing & frequency shaping</p>
                </div>
                <button
                  type="button"
                  aria-label="Close Equalizer"
                  onClick={() => setEqOpen(false)}
                  className="rounded-lg p-1.5 text-zinc-500 hover:bg-black/5 dark:hover:bg-white/10"
                >
                  <X weight="light" className="h-4 w-4" />
                </button>
              </div>

              {drmBlocked ? (
                <div className="flex items-start gap-2.5 rounded-2xl border border-amber-500/30 bg-amber-500/10 p-3 text-xs text-amber-700 dark:text-amber-300">
                  <Warning weight="fill" className="mt-0.5 h-4 w-4 shrink-0" />
                  <p>
                    Widevine DRM protects this stream at the WebView2 CDM layer, so Web Audio API
                    filter nodes are bypassed by browser security policy. Output device routing
                    remains active, and your EQ curve is saved.
                  </p>
                </div>
              ) : (
                widevine?.supported && (
                  <div className="flex items-start gap-2.5 rounded-2xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-white/[0.04] p-3 text-xs text-zinc-600 dark:text-zinc-300">
                    <Info weight="light" className="mt-0.5 h-4 w-4 shrink-0 text-accent" />
                    <p>
                      Widevine CDM is active in WebView2. Protected Apple Music streams bypass Web
                      Audio DSP filters once playback attaches; non-DRM streams use the 10-band
                      filters live.
                    </p>
                  </div>
                )
              )}

              <div className="flex flex-wrap items-center gap-1.5">
                {EQ_PRESETS.map((preset) => {
                  const selected = activePresetId === preset.id;
                  return (
                    <button
                      key={preset.id}
                      type="button"
                      disabled={drmBlocked}
                      onClick={() => applyGains(preset.gains)}
                      className={`rounded-full px-3 py-1 text-[11px] font-medium transition-colors disabled:opacity-40 ${
                        selected
                          ? "bg-accent text-white"
                          : "border border-black/10 dark:border-white/10 text-zinc-600 dark:text-zinc-300 hover:bg-black/5 dark:hover:bg-white/10"
                      }`}
                    >
                      {preset.label}
                    </button>
                  );
                })}
              </div>

              <div className="grid grid-cols-10 gap-2 pt-1">
                {BANDS.map((label, idx) => (
                  <div key={label} className="flex flex-col items-center gap-2">
                    <span className="font-mono text-[10px] text-zinc-500">
                      {gains[idx] > 0 ? `+${gains[idx]}` : gains[idx]}
                    </span>
                    <input
                      type="range"
                      min={-12}
                      max={12}
                      step={1}
                      disabled={drmBlocked}
                      value={gains[idx]}
                      onChange={(e) => handleBandChange(idx, parseFloat(e.target.value))}
                      aria-label={`${label} Hz band`}
                      className="h-28 w-2 cursor-pointer accent-accent [writing-mode:vertical-lr] [direction:rtl] disabled:opacity-40"
                    />
                    <span className="font-mono text-[10px] text-zinc-500">{label}</span>
                  </div>
                ))}
              </div>

              <div className="flex items-center justify-between border-t border-black/5 dark:border-white/10 pt-4">
                <div className="flex items-center gap-2 flex-1 mr-3">
                  <SpeakerHigh weight="light" className="h-4 w-4 text-zinc-500 shrink-0" />
                  <select
                    value={selectedDevice}
                    aria-label="Audio output device"
                    onChange={async (e) => {
                      const id = e.target.value;
                      void updateSettings({ audioOutputDeviceId: id }).catch(() => {});
                      const ok = await musicKit.setOutputDevice(id).catch(() => false);
                      addToast({
                        type: ok ? "success" : "info",
                        title: ok
                          ? "Output device updated"
                          : "Saved output device (applies when playback starts)",
                      });
                    }}
                    className="w-full rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-zinc-900 px-2.5 py-1.5 text-xs focus:outline-none"
                  >
                    <option value="">System Default Output</option>
                    {selectedDevice &&
                      !devices.some((d) => d.deviceId === selectedDevice) && (
                        <option value={selectedDevice}>Saved Device (Disconnected)</option>
                      )}
                    {devices.map((d) => (
                      <option key={d.deviceId} value={d.deviceId}>
                        {d.label || `Audio Device (${d.deviceId.slice(0, 8)})`}
                      </option>
                    ))}
                  </select>
                </div>

                <button
                  type="button"
                  onClick={handleReset}
                  className="rounded-xl border border-black/10 dark:border-white/10 px-3 py-1.5 text-xs font-medium hover:bg-black/5 dark:hover:bg-white/10"
                >
                  Flat EQ
                </button>
              </div>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
