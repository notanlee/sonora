import { useEffect, useRef, useState } from "react";
import Hls from "hls.js";
import { MusicNote } from "@phosphor-icons/react";
import { useSettingsStore } from "../stores/settingsStore";

interface ArtworkMediaProps {
  src?: string;
  videoUrl?: string;
  alt: string;
  className?: string;
  imgClassName?: string;
  objectPosition?: string;
  roundedClass?: string;
}

function isHlsStreamUrl(url: string): boolean {
  try {
    const parsed = new URL(url, "https://example.invalid");
    if (/\.m3u8$/i.test(parsed.pathname) || parsed.search.toLowerCase().includes(".m3u8")) {
      return true;
    }
  } catch {
    // Fall through to pattern check
  }
  return /\.m3u8(\?|#|$)/i.test(url) || url.toLowerCase().includes(".m3u8");
}

export function ArtworkMedia({
  src,
  videoUrl,
  alt,
  className = "",
  imgClassName = "",
  objectPosition,
  roundedClass = "rounded-2xl",
}: ArtworkMediaProps) {
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const animatedEnabled = useSettingsStore((s) => s.settings.animatedArtwork);
  const [videoReady, setVideoReady] = useState(false);
  const [videoFailed, setVideoFailed] = useState(false);

  const reducedMotion =
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  const shouldPlayVideo = Boolean(videoUrl && animatedEnabled && !reducedMotion);

  useEffect(() => {
    setVideoReady(false);
    setVideoFailed(false);
    const el = videoRef.current;
    if (!shouldPlayVideo || !videoUrl || !el) return;

    let hls: Hls | null = null;
    const isHls = isHlsStreamUrl(videoUrl);

    if (isHls) {
      if (Hls.isSupported()) {
        hls = new Hls({ enableWorker: true, lowLatencyMode: false });
        hls.loadSource(videoUrl);
        hls.attachMedia(el);
        hls.on(Hls.Events.MANIFEST_PARSED, () => {
          el.play().catch(() => {});
        });
        hls.on(Hls.Events.ERROR, (_event, data) => {
          if (data?.fatal) {
            hls?.destroy();
            hls = null;
            setVideoReady(false);
            setVideoFailed(true);
          }
        });
      } else if (el.canPlayType("application/vnd.apple.mpegurl")) {
        el.src = videoUrl;
        el.play().catch(() => {});
      } else {
        setVideoFailed(true);
      }
    } else {
      el.src = videoUrl;
      el.play().catch(() => {});
    }

    return () => {
      if (hls) {
        hls.destroy();
      } else {
        if (typeof el.removeAttribute === "function") {
          el.removeAttribute("src");
        }
        if (typeof el.load === "function") {
          try {
            el.load();
          } catch {
            // Ignore cleanup load errors in synthetic environments
          }
        }
      }
    };
  }, [shouldPlayVideo, videoUrl]);

  const mediaStyle = objectPosition ? { objectPosition } : undefined;

  return (
    <div
      className={`relative overflow-hidden bg-zinc-200/50 dark:bg-zinc-900/60 ${roundedClass} ${className}`}
    >
      {src ? (
        <img
          src={src}
          alt={alt}
          loading="lazy"
          decoding="async"
          style={mediaStyle}
          className={`h-full w-full object-cover transition-opacity duration-500 ease-spring ${imgClassName}`}
        />
      ) : (
        <div className="flex h-full w-full items-center justify-center text-zinc-400 dark:text-zinc-600">
          <MusicNote weight="light" className="h-1/3 w-1/3" />
        </div>
      )}

      {shouldPlayVideo && !videoFailed && (
        <video
          ref={videoRef}
          muted
          loop
          playsInline
          autoPlay
          style={mediaStyle}
          onCanPlay={() => setVideoReady(true)}
          onError={() => {
            setVideoReady(false);
            setVideoFailed(true);
          }}
          className={`pointer-events-none absolute inset-0 h-full w-full object-cover transition-opacity duration-700 ease-spring ${imgClassName} ${
            videoReady ? "opacity-100" : "opacity-0"
          }`}
        />
      )}
    </div>
  );
}
