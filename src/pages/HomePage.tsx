import { useEffect, useState } from "react";
import { SignIn, Sparkle } from "@phosphor-icons/react";
import { api } from "../lib/tauri";
import type { AppleResource } from "../types/apple";
import { useAuthStore } from "../stores/authStore";
import { useUiStore } from "../stores/uiStore";
import { ResourceCard } from "../components/ResourceCard";

export function HomePage() {
  const { status } = useAuthStore();
  const setLoginModalOpen = useUiStore((s) => s.setLoginModalOpen);

  const [recommendations, setRecommendations] = useState<AppleResource[]>([]);
  const [recentlyPlayed, setRecentlyPlayed] = useState<AppleResource[]>([]);
  const [heavyRotation, setHeavyRotation] = useState<AppleResource[]>([]);
  const [chartsFallback, setChartsFallback] = useState<AppleResource[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let active = true;
    setLoading(true);

    if (status.isSignedIn) {
      api
        .getHomeFeed()
        .then((feed) => {
          if (!active) return;
          setRecommendations(feed.recommendations || []);
          setRecentlyPlayed(feed.recentlyPlayed || []);
          setHeavyRotation(feed.heavyRotation || []);
        })
        .catch(() => {})
        .finally(() => {
          if (active) setLoading(false);
        });
    } else {
      api
        .getBrowseCharts("albums,playlists", 12)
        .then((charts) => {
          if (!active) return;
          const albums = charts.results?.albums?.[0]?.data || [];
          const playlists = charts.results?.playlists?.[0]?.data || [];
          setChartsFallback([...playlists.slice(0, 6), ...albums.slice(0, 6)]);
        })
        .catch(() => {})
        .finally(() => {
          if (active) setLoading(false);
        });
    }

    return () => {
      active = false;
    };
  }, [status.isSignedIn]);

  return (
    <div className="space-y-10 pb-28">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <span className="inline-flex items-center gap-1.5 rounded-full border border-black/10 dark:border-white/10 bg-white/60 dark:bg-white/[0.06] px-3 py-1 text-[10px] font-semibold uppercase tracking-[0.18em] text-zinc-600 dark:text-zinc-300">
            <Sparkle weight="fill" className="h-3 w-3 text-accent" />
            Listen Now
          </span>
          <h1 className="mt-2 font-display text-3xl font-bold tracking-tight">Home</h1>
        </div>
      </div>

      {!status.isSignedIn && (
        <div className="bezel-shell">
          <div className="bezel-core flex flex-col md:flex-row items-start md:items-center justify-between gap-4 p-6">
            <div className="space-y-1">
              <h2 className="font-display text-lg font-bold">
                Connect Your Apple Music Subscription
              </h2>
              <p className="text-xs text-zinc-500 dark:text-zinc-400 max-w-xl">
                Sign in with your Apple ID to unlock your personal Made For You mixes, Heavy
                Rotation, Recently Played, full-track Widevine playback, and Library sync.
              </p>
            </div>
            <button
              type="button"
              onClick={() => setLoginModalOpen(true)}
              className="group flex shrink-0 items-center gap-3 rounded-full bg-accent px-5 py-2.5 text-xs font-semibold text-white shadow-lg transition-transform active:scale-[0.98]"
            >
              <span>Sign In Now</span>
              <span className="flex h-6 w-6 items-center justify-center rounded-full bg-white/20">
                <SignIn weight="light" className="h-3.5 w-3.5" />
              </span>
            </button>
          </div>
        </div>
      )}

      {loading ? (
        <div className="grid grid-cols-2 md:grid-cols-4 lg:grid-cols-6 gap-4">
          {Array.from({ length: 6 }).map((_, i) => (
            <div
              key={i}
              className="aspect-square rounded-3xl bg-black/5 dark:bg-white/[0.04] animate-pulse"
            />
          ))}
        </div>
      ) : (
        <>
          {recommendations.map((group) => {
            const rawTitle = group.attributes?.title as
              | string
              | { stringForDisplay?: string }
              | undefined;
            const title =
              typeof rawTitle === "string"
                ? rawTitle
                : rawTitle?.stringForDisplay || "Made For You";
            const items = group.relationships?.contents?.data || [];
            if (items.length === 0) return null;
            return (
              <section key={group.id} className="space-y-4">
                <h2 className="font-display text-xl font-bold tracking-tight">
                  {title}
                </h2>
                <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4">
                  {items.slice(0, 12).map((item) => (
                    <ResourceCard key={item.id} item={item} />
                  ))}
                </div>
              </section>
            );
          })}

          {recentlyPlayed.length > 0 && (
            <section className="space-y-4">
              <h2 className="font-display text-xl font-bold tracking-tight">Recently Played</h2>
              <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4">
                {recentlyPlayed.slice(0, 12).map((item) => (
                  <ResourceCard key={item.id} item={item} />
                ))}
              </div>
            </section>
          )}

          {heavyRotation.length > 0 && (
            <section className="space-y-4">
              <h2 className="font-display text-xl font-bold tracking-tight">Heavy Rotation</h2>
              <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4">
                {heavyRotation.slice(0, 12).map((item) => (
                  <ResourceCard key={item.id} item={item} />
                ))}
              </div>
            </section>
          )}

          {!status.isSignedIn && chartsFallback.length > 0 && (
            <section className="space-y-4">
              <h2 className="font-display text-xl font-bold tracking-tight">
                Featured Charts ({status.storefront.toUpperCase()})
              </h2>
              <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4">
                {chartsFallback.map((item) => (
                  <ResourceCard key={item.id} item={item} />
                ))}
              </div>
            </section>
          )}
        </>
      )}
    </div>
  );
}
