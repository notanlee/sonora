export interface LyricLineSizingInput {
  text: string;
  isBackground?: boolean;
}

export interface LyricsSizingOptions {
  containerWidthPx: number;
  cinema: boolean;
  compactMini?: boolean;
  fontFamily?: string;
}

export interface SingleLineSizingOptions {
  containerWidthPx: number;
  cinema: boolean;
  compactMini?: boolean;
  isBackground?: boolean;
  fontFamily?: string;
}

const DEFAULT_FONT_FAMILY =
  '"Plus Jakarta Sans", "Geist", "Segoe UI Variable", system-ui, sans-serif';

const NARROW_CHARS = new Set([
  "i",
  "l",
  "I",
  "1",
  "!",
  ".",
  ",",
  ":",
  ";",
  "'",
  '"',
  "|",
  "`",
  "(",
  ")",
  "[",
  "]",
]);

const SEMI_NARROW_CHARS = new Set(["f", "j", "r", "t", "-", "/", "\\"]);
const WIDE_CHARS = new Set(["W", "M", "w", "m", "@", "%", "&", "#"]);

let canvasCtxChecked = false;
let cachedCanvasCtx: CanvasRenderingContext2D | null = null;

function clamp(min: number, value: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}

function getCanvasMeasureContext(): CanvasRenderingContext2D | null {
  if (canvasCtxChecked) return cachedCanvasCtx;
  canvasCtxChecked = true;
  if (typeof document === "undefined") return null;
  try {
    const canvas = document.createElement("canvas");
    if (typeof canvas?.getContext !== "function") return null;
    const ctx = canvas.getContext("2d");
    if (ctx && typeof ctx.measureText === "function") {
      cachedCanvasCtx = ctx;
      return cachedCanvasCtx;
    }
  } catch {
    // Canvas 2D unavailable (e.g. jsdom without canvas)
  }
  return null;
}

function isWideGlyph(codePoint: number): boolean {
  return (
    (codePoint >= 0x3000 && codePoint <= 0x303f) || // CJK symbols & punctuation
    (codePoint >= 0x3040 && codePoint <= 0x30ff) || // Hiragana & Katakana
    (codePoint >= 0x4e00 && codePoint <= 0x9fff) || // CJK unified ideographs
    (codePoint >= 0xac00 && codePoint <= 0xd7af) || // Hangul syllables
    (codePoint >= 0xff00 && codePoint <= 0xffef) || // Fullwidth forms
    (codePoint >= 0x1f300 && codePoint <= 0x1faff) // Emoji
  );
}

export function estimateGlyphTextWidth(text: string, fontSizePx: number): number {
  let totalWeight = 0;
  for (const ch of text) {
    if (ch === " " || ch === "\t") {
      totalWeight += 0.28;
      continue;
    }
    const cp = ch.codePointAt(0) ?? 0;
    if (isWideGlyph(cp)) {
      totalWeight += 1.0;
    } else if (NARROW_CHARS.has(ch)) {
      totalWeight += 0.3;
    } else if (SEMI_NARROW_CHARS.has(ch)) {
      totalWeight += 0.4;
    } else if (WIDE_CHARS.has(ch)) {
      totalWeight += 0.78;
    } else if (cp >= 65 && cp <= 90) {
      totalWeight += 0.64;
    } else if (cp >= 48 && cp <= 57) {
      totalWeight += 0.58;
    } else {
      totalWeight += 0.56;
    }
  }
  return totalWeight * fontSizePx;
}

function measureTextWidthPx(
  text: string,
  fontSizePx: number,
  fontFamily: string
): number {
  const ctx = getCanvasMeasureContext();
  if (ctx) {
    ctx.font = `600 ${fontSizePx}px ${fontFamily}`;
    const measured = ctx.measureText(text).width;
    if (Number.isFinite(measured) && measured > 0) {
      return measured;
    }
  }
  return estimateGlyphTextWidth(text, fontSizePx);
}

function resolveContainerWidth(
  containerWidthPx: number,
  cinema: boolean,
  compactMini?: boolean
): number {
  if (Number.isFinite(containerWidthPx) && containerWidthPx > 0) {
    return containerWidthPx;
  }
  if (cinema) return 640;
  if (compactMini) return 300;
  return 320;
}

function resolvePaddingAndIndent(
  effectiveContainerWidth: number,
  cinema: boolean,
  compactMini?: boolean
): { horizontalPaddingPx: number; indentPx: number } {
  if (compactMini) {
    return {
      horizontalPaddingPx: 40, // px-5 => 2 * 20px
      indentPx: 0,
    };
  }
  if (cinema) {
    const viewportWidth =
      typeof window !== "undefined" &&
      Number.isFinite(window.innerWidth) &&
      window.innerWidth > 0
        ? window.innerWidth
        : effectiveContainerWidth;
    return {
      horizontalPaddingPx: 2 * clamp(20, viewportWidth * 0.03, 40), // px-[clamp(1.25rem,3vw,2.5rem)]
      indentPx: clamp(16, viewportWidth * 0.02, 28), // pl-[clamp(1rem,2vw,1.75rem)]
    };
  }
  return {
    horizontalPaddingPx: 48, // px-6 => 2 * 24px
    indentPx: 20, // pl-5 => 20px
  };
}

function resolveSizeBounds(
  effectiveContainerWidth: number,
  cinema: boolean,
  compactMini: boolean,
  isBackground: boolean
): { basePx: number; minPx: number } {
  if (compactMini) {
    return {
      basePx: 14,
      minPx: 11.5,
    };
  }
  if (cinema) {
    if (isBackground) {
      return {
        basePx: clamp(16, effectiveContainerWidth * 0.028, 24),
        minPx: 13,
      };
    }
    return {
      basePx: clamp(22, effectiveContainerWidth * 0.042, 40),
      minPx: 16,
    };
  }
  if (isBackground) {
    return {
      basePx: 15,
      minPx: 12,
    };
  }
  return {
    basePx: 19,
    minPx: 13,
  };
}

export function computeSingleLineFontSize(
  lineOrText: string | LyricLineSizingInput,
  options: SingleLineSizingOptions
): number {
  const text = typeof lineOrText === "string" ? lineOrText : lineOrText.text;
  const isBackground =
    typeof lineOrText === "string"
      ? Boolean(options.isBackground)
      : Boolean(lineOrText.isBackground ?? options.isBackground);
  const compactMini = Boolean(options.compactMini);
  const cinema = Boolean(options.cinema) && !compactMini;
  const fontFamily = options.fontFamily || DEFAULT_FONT_FAMILY;

  const effectiveContainerWidth = resolveContainerWidth(
    options.containerWidthPx,
    cinema,
    compactMini
  );
  const { horizontalPaddingPx, indentPx } = resolvePaddingAndIndent(
    effectiveContainerWidth,
    cinema,
    compactMini
  );
  const buttonWidthRatio = cinema ? 0.92 : 0.94;
  const rawContentWidthPx =
    effectiveContainerWidth - horizontalPaddingPx - (isBackground ? indentPx : 0);
  const availableWidthPx = Math.max(180, rawContentWidthPx * buttonWidthRatio);

  const { basePx, minPx } = resolveSizeBounds(
    effectiveContainerWidth,
    cinema,
    compactMini,
    isBackground
  );
  const roundedBasePx = Math.round(basePx * 10) / 10;

  const trimmed = text.trim();
  if (!trimmed) {
    return roundedBasePx;
  }

  // Target <= 2 lines with word-wrap slack
  const budgetPx = availableWidthPx * 1.85;
  const measuredWidthPx = measureTextWidthPx(trimmed, basePx, fontFamily);

  if (!Number.isFinite(measuredWidthPx) || measuredWidthPx <= budgetPx) {
    return roundedBasePx;
  }

  const scaledPx = Math.floor(basePx * (budgetPx / measuredWidthPx) * 10) / 10;
  return clamp(minPx, scaledPx, roundedBasePx);
}

export function computeLyricLineFontSizes(
  lines: ReadonlyArray<LyricLineSizingInput>,
  options: LyricsSizingOptions
): number[] {
  return lines.map((line) =>
    computeSingleLineFontSize(line, {
      containerWidthPx: options.containerWidthPx,
      cinema: options.cinema,
      compactMini: options.compactMini,
      fontFamily: options.fontFamily,
    })
  );
}
