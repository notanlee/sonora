export interface MeshPalette {
  primary: string;
  secondary: string;
  tertiary: string;
}

const DEFAULT_PALETTE: MeshPalette = {
  primary: "rgb(250, 45, 72)",
  secondary: "rgb(99, 102, 241)",
  tertiary: "rgb(14, 165, 233)",
};

export async function extractPaletteFromImage(url: string): Promise<MeshPalette> {
  if (!url) return DEFAULT_PALETTE;

  return new Promise((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      try {
        const canvas = document.createElement("canvas");
        const size = 24;
        canvas.width = size;
        canvas.height = size;
        const ctx = canvas.getContext("2d");
        if (!ctx) {
          resolve(DEFAULT_PALETTE);
          return;
        }
        ctx.drawImage(img, 0, 0, size, size);
        const data = ctx.getImageData(0, 0, size, size).data;

        const buckets: Array<{ r: number; g: number; b: number; sat: number }> = [];
        for (let i = 0; i < data.length; i += 4) {
          const r = data[i];
          const g = data[i + 1];
          const b = data[i + 2];
          const max = Math.max(r, g, b);
          const min = Math.min(r, g, b);
          const lum = (max + min) / 2;
          if (lum < 25 || lum > 235) continue;
          const sat = max === 0 ? 0 : (max - min) / max;
          buckets.push({ r, g, b, sat });
        }

        if (buckets.length < 3) {
          resolve(DEFAULT_PALETTE);
          return;
        }

        buckets.sort((a, b) => b.sat - a.sat);
        const p = buckets[0];
        const s = buckets[Math.floor(buckets.length * 0.35)] || p;
        const t = buckets[Math.floor(buckets.length * 0.7)] || s;

        resolve({
          primary: `rgb(${p.r}, ${p.g}, ${p.b})`,
          secondary: `rgb(${s.r}, ${s.g}, ${s.b})`,
          tertiary: `rgb(${t.r}, ${t.g}, ${t.b})`,
        });
      } catch {
        resolve(DEFAULT_PALETTE);
      }
    };
    img.onerror = () => resolve(DEFAULT_PALETTE);
    img.src = url;
  });
}
