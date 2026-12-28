/**
 * Pure in-memory 8x8 offscreen canvas dominant accent extractor for album art.
 * - Zero disk I/O, zero external APIs.
 * - Samples an already-decoded data URL once per track and caches the result.
 * - Ignores near-black, near-white, and desaturated grey pixels so glow stays tasteful.
 */

export interface AlbumAccent {
  r: number;
  g: number;
  b: number;
  /** Subtle RGBA string for whisper-thin rim sheen. */
  rimCss: string;
  /** Soft ambient halo color behind companion eyes. */
  haloCss: string;
}

const SAMPLE_SIZE = 8;
let cachedSrc: string | null = null;
let cachedAccent: AlbumAccent | null = null;
let sharedCanvas: HTMLCanvasElement | null = null;
let sharedCtx: CanvasRenderingContext2D | null = null;

function ensureContext(): CanvasRenderingContext2D | null {
  if (typeof document === "undefined") return null;
  if (!sharedCanvas) {
    sharedCanvas = document.createElement("canvas");
    sharedCanvas.width = SAMPLE_SIZE;
    sharedCanvas.height = SAMPLE_SIZE;
    sharedCtx = sharedCanvas.getContext("2d", { willReadFrequently: true });
  }
  return sharedCtx;
}

function rgbToSat(r: number, g: number, b: number): number {
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  if (max === 0) return 0;
  return (max - min) / max;
}

function rgbToLuma(r: number, g: number, b: number): number {
  return (0.299 * r + 0.587 * g + 0.114 * b) / 255;
}

/**
 * Gently lifts overly dark colors so the whisper-thin rim glow remains luminous
 * on dark translucent frosted glass without ever looking neon.
 */
function normalizeGlowRgb(r: number, g: number, b: number): [number, number, number] {
  const luma = rgbToLuma(r, g, b);
  if (luma < 0.36) {
    const lift = 0.36 - luma;
    return [
      Math.min(255, Math.round(r + lift * 210)),
      Math.min(255, Math.round(g + lift * 210)),
      Math.min(255, Math.round(b + lift * 210)),
    ];
  }
  return [Math.round(r), Math.round(g), Math.round(b)];
}

export async function extractAlbumAccent(
  dataUrl: string | null | undefined,
): Promise<AlbumAccent | null> {
  if (!dataUrl || !dataUrl.startsWith("data:image/")) {
    return null;
  }
  if (cachedSrc === dataUrl) {
    return cachedAccent;
  }

  const ctx = ensureContext();
  if (!ctx) return null;

  return new Promise((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      try {
        ctx.clearRect(0, 0, SAMPLE_SIZE, SAMPLE_SIZE);
        ctx.drawImage(img, 0, 0, SAMPLE_SIZE, SAMPLE_SIZE);
        const { data } = ctx.getImageData(0, 0, SAMPLE_SIZE, SAMPLE_SIZE);

        let weightSum = 0;
        let rSum = 0;
        let gSum = 0;
        let bSum = 0;

        for (let i = 0; i < data.length; i += 4) {
          const a = data[i + 3];
          if (a < 180) continue;
          const r = data[i];
          const g = data[i + 1];
          const b = data[i + 2];
          const luma = rgbToLuma(r, g, b);
          if (luma < 0.08 || luma > 0.94) continue;
          const sat = rgbToSat(r, g, b);
          if (sat < 0.14) continue;
          const weight = sat * sat * (1 - Math.abs(luma - 0.5) * 0.7);
          rSum += r * weight;
          gSum += g * weight;
          bSum += b * weight;
          weightSum += weight;
        }

        if (weightSum < 0.05) {
          cachedSrc = dataUrl;
          cachedAccent = null;
          resolve(null);
          return;
        }

        const [nr, ng, nb] = normalizeGlowRgb(
          rSum / weightSum,
          gSum / weightSum,
          bSum / weightSum,
        );

        const accent: AlbumAccent = {
          r: nr,
          g: ng,
          b: nb,
          rimCss: `rgba(${nr}, ${ng}, ${nb}, 0.28)`,
          haloCss: `rgba(${nr}, ${ng}, ${nb}, 0.22)`,
        };
        cachedSrc = dataUrl;
        cachedAccent = accent;
        resolve(accent);
      } catch {
        cachedSrc = dataUrl;
        cachedAccent = null;
        resolve(null);
      }
    };
    img.onerror = () => {
      cachedSrc = dataUrl;
      cachedAccent = null;
      resolve(null);
    };
    img.src = dataUrl;
  });
}
