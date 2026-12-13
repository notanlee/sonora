import { useUiStore } from "../stores/uiStore";

export function MeshGradient({ intense = false }: { intense?: boolean }) {
  const palette = useUiStore((s) => s.meshPalette);

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none fixed inset-0 z-0 overflow-hidden"
    >
      <div
        className={`mesh-orb-a absolute -left-[8vw] -top-[8vh] rounded-full blur-3xl transition-opacity duration-1000 ease-spring ${
          intense
            ? "h-[clamp(340px,62vh,780px)] w-[clamp(340px,62vh,780px)]"
            : "h-[clamp(280px,42vw,680px)] w-[clamp(280px,42vw,680px)]"
        }`}
        style={{
          background: `radial-gradient(circle, ${palette.primary} 0%, transparent 70%)`,
          opacity: intense ? 0.36 : 0.16,
        }}
      />
      <div
        className={`mesh-orb-b absolute right-[-8vw] top-[18%] rounded-full blur-3xl transition-opacity duration-1000 ease-spring ${
          intense
            ? "h-[clamp(300px,56vh,720px)] w-[clamp(300px,56vh,720px)]"
            : "h-[clamp(260px,38vw,620px)] w-[clamp(260px,38vw,620px)]"
        }`}
        style={{
          background: `radial-gradient(circle, ${palette.secondary} 0%, transparent 70%)`,
          opacity: intense ? 0.32 : 0.14,
        }}
      />
      <div
        className={`mesh-orb-c absolute bottom-[-12vh] left-[28%] rounded-full blur-3xl transition-opacity duration-1000 ease-spring ${
          intense
            ? "h-[clamp(360px,64vh,820px)] w-[clamp(360px,64vh,820px)]"
            : "h-[clamp(300px,44vw,700px)] w-[clamp(300px,44vw,700px)]"
        }`}
        style={{
          background: `radial-gradient(circle, ${palette.tertiary} 0%, transparent 70%)`,
          opacity: intense ? 0.28 : 0.12,
        }}
      />
    </div>
  );
}
