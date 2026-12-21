#!/usr/bin/env node
/**
 * Sonora Showcase Video Builder (@vercel/sandbox + FFmpeg)
 *
 * Uploads captured PNG frames (e.g. from agent-desktop) into an isolated
 * Vercel Sandbox microVM, installs FFmpeg + DejaVu fonts if absent, assembles
 * a 1080p MP4 story with smooth xfade crossfades and clean lower-third captions,
 * downloads the rendered MP4 to `d:\New folder (2)\sonora_showcase.mp4`, and
 * stops the sandbox cleanly.
 */

import fs from "node:fs";
import fsp from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { APIError, Sandbox, StreamError } from "@vercel/sandbox";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, "..");

const DEFAULT_FRAMES_DIR = path.join(REPO_ROOT, "showcase_frames");
const DEFAULT_OUTPUT_PATH = path.join(REPO_ROOT, "sonora_showcase.mp4");
const DEFAULT_SLIDE_DURATION_SEC = 4.2;
const DEFAULT_FADE_DURATION_SEC = 0.65;
const DEFAULT_FPS = 30;
const SANDBOX_WORK_DIR = "/vercel/sandbox";
const SANDBOX_FRAMES_DIR = `${SANDBOX_WORK_DIR}/frames`;
const SANDBOX_CAPTIONS_DIR = `${SANDBOX_WORK_DIR}/captions`;
const SANDBOX_OUT_PATH = `${SANDBOX_WORK_DIR}/sonora_showcase.mp4`;

export const DEFAULT_CHAPTERS = [
  {
    key: "apple-music-ui",
    title: "Apple Music UI",
    subtitle: "Native Rust shell with crisp Home, Library & Now Playing views",
    durationSec: 4.2,
  },
  {
    key: "adaptive-artwork-contrast",
    title: "Light / Dark Adaptive Artwork Contrast",
    subtitle: "Dynamic cover-art backdrops tuned for legible light & dark contrast",
    durationSec: 4.2,
  },
  {
    key: "song-transitions",
    title: "Song Transitions",
    subtitle: "Smooth track changes with animated artwork & backdrop crossfades",
    durationSec: 4.2,
  },
  {
    key: "lyrics-scroll-back",
    title: "Lyrics Scroll-Back on Previous",
    subtitle: "Synced lyrics re-anchor immediately when skipping to Previous track",
    durationSec: 4.2,
  },
  {
    key: "live-ram-readout",
    title: "Live <80 MB RAM Readout",
    subtitle: "Lean Rust core & streaming pipeline staying under 80 MB total RAM",
    durationSec: 4.5,
  },
];

function parseArgs(argv) {
  const opts = {
    framesDir: DEFAULT_FRAMES_DIR,
    manifestPath: null,
    outputPath: DEFAULT_OUTPUT_PATH,
    slideDurationSec: DEFAULT_SLIDE_DURATION_SEC,
    fadeDurationSec: DEFAULT_FADE_DURATION_SEC,
    fps: DEFAULT_FPS,
    checkAuth: false,
    help: false,
    inputs: [],
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--help" || arg === "-h") {
      opts.help = true;
    } else if (arg === "--check-auth") {
      opts.checkAuth = true;
    } else if (arg === "--frames-dir" && i + 1 < argv.length) {
      opts.framesDir = path.resolve(argv[++i]);
    } else if (arg === "--manifest" && i + 1 < argv.length) {
      opts.manifestPath = path.resolve(argv[++i]);
    } else if ((arg === "--output" || arg === "-o") && i + 1 < argv.length) {
      opts.outputPath = path.resolve(argv[++i]);
    } else if (arg === "--duration" && i + 1 < argv.length) {
      opts.slideDurationSec = Number(argv[++i]);
    } else if (arg === "--fade" && i + 1 < argv.length) {
      opts.fadeDurationSec = Number(argv[++i]);
    } else if (arg === "--fps" && i + 1 < argv.length) {
      opts.fps = Number(argv[++i]);
    } else if (!arg.startsWith("-")) {
      opts.inputs.push(path.resolve(arg));
    } else {
      throw new Error(`Unknown option: ${arg}`);
    }
  }

  if (!Number.isFinite(opts.slideDurationSec) || opts.slideDurationSec <= 0) {
    throw new Error(`Invalid --duration value: ${opts.slideDurationSec}`);
  }
  if (!Number.isFinite(opts.fadeDurationSec) || opts.fadeDurationSec < 0) {
    throw new Error(`Invalid --fade value: ${opts.fadeDurationSec}`);
  }
  if (!Number.isFinite(opts.fps) || opts.fps < 1 || opts.fps > 120) {
    throw new Error(`Invalid --fps value: ${opts.fps}`);
  }

  return opts;
}

function printUsage() {
  console.log(`Usage: node scripts/build_showcase.mjs [options] [frame1.png frame2.png ...]

Options:
  --frames-dir <dir>   Directory with PNG frames (default: showcase_frames/)
  --manifest <json>    JSON array of { file, title, subtitle, durationSec }
  -o, --output <mp4>   Output MP4 path (default: sonora_showcase.mp4)
  --duration <sec>     Default duration per slide in seconds (default: ${DEFAULT_SLIDE_DURATION_SEC})
  --fade <sec>         Crossfade duration in seconds (default: ${DEFAULT_FADE_DURATION_SEC})
  --fps <n>            Output frame rate (default: ${DEFAULT_FPS})
  --check-auth         Verify Vercel Sandbox credential readiness without running a VM
  -h, --help           Show this help message
`);
}

function loadEnvFiles(dir) {
  for (const name of [".env.local", ".env"]) {
    const filePath = path.join(dir, name);
    if (!fs.existsSync(filePath)) continue;
    const raw = fs.readFileSync(filePath, "utf8");
    for (const line of raw.split(/\r?\n/)) {
      const trimmed = line.trim();
      if (!trimmed || trimmed.startsWith("#")) continue;
      const eq = trimmed.indexOf("=");
      if (eq <= 0) continue;
      const key = trimmed.slice(0, eq).trim();
      let val = trimmed.slice(eq + 1).trim();
      if (
        (val.startsWith('"') && val.endsWith('"')) ||
        (val.startsWith("'") && val.endsWith("'"))
      ) {
        val = val.slice(1, -1);
      }
      if (!(key in process.env)) {
        process.env[key] = val;
      }
    }
  }
}

export function inspectVercelAuthReadiness() {
  loadEnvFiles(REPO_ROOT);
  loadEnvFiles(__dirname);

  const hasOidcToken = Boolean(process.env.VERCEL_OIDC_TOKEN);
  const hasAccessToken = Boolean(process.env.VERCEL_TOKEN);
  const hasTeamId = Boolean(process.env.VERCEL_TEAM_ID);
  const hasProjectId = Boolean(process.env.VERCEL_PROJECT_ID);
  const linkedProjectPath = path.join(REPO_ROOT, ".vercel", "project.json");
  const hasLinkedProject = fs.existsSync(linkedProjectPath);
  const cliAuthPath = path.join(
    process.env.APPDATA || path.join(os.homedir(), ".config"),
    "com.vercel.cli",
    "Data",
    "auth.json"
  );
  const hasCliAuthFile = fs.existsSync(cliAuthPath);
  const isInteractiveTty = Boolean(process.stdout.isTTY && process.stdin.isTTY);

  const hasExplicitTokenTuple = hasAccessToken && hasTeamId && hasProjectId;
  const readyNonInteractive = hasOidcToken || hasExplicitTokenTuple;
  const readyInteractiveFallback = hasCliAuthFile && isInteractiveTty;

  let mode = "missing";
  if (hasExplicitTokenTuple) mode = "access-token";
  else if (hasOidcToken) mode = "oidc-token";
  else if (readyInteractiveFallback) mode = "cli-oauth-interactive";

  return {
    ready: readyNonInteractive || readyInteractiveFallback,
    readyNonInteractive,
    mode,
    hasOidcToken,
    hasAccessToken,
    hasTeamId,
    hasProjectId,
    hasLinkedProject,
    hasCliAuthFile,
    isInteractiveTty,
  };
}

function buildSandboxAuthParams(auth) {
  if (auth.mode === "access-token") {
    return {
      token: process.env.VERCEL_TOKEN,
      teamId: process.env.VERCEL_TEAM_ID,
      projectId: process.env.VERCEL_PROJECT_ID,
    };
  }
  return {};
}

async function resolveSlides(opts) {
  const manifestCandidate =
    opts.manifestPath || path.join(opts.framesDir, "manifest.json");

  if (opts.manifestPath && !fs.existsSync(opts.manifestPath)) {
    throw new Error(`Manifest file not found: ${opts.manifestPath}`);
  }

  if (fs.existsSync(manifestCandidate)) {
    const raw = JSON.parse(await fsp.readFile(manifestCandidate, "utf8"));
    if (!Array.isArray(raw) || raw.length === 0) {
      throw new Error(`Manifest must be a non-empty JSON array: ${manifestCandidate}`);
    }
    const baseDir = path.dirname(manifestCandidate);
    return raw.map((entry, idx) => {
      const filePath = path.resolve(baseDir, entry.file);
      if (!fs.existsSync(filePath)) {
        throw new Error(`Slide file missing (${idx}): ${filePath}`);
      }
      const fallback = DEFAULT_CHAPTERS[idx % DEFAULT_CHAPTERS.length];
      return {
        filePath,
        title: String(entry.title ?? fallback.title),
        subtitle: String(entry.subtitle ?? fallback.subtitle),
        durationSec: Number(entry.durationSec ?? opts.slideDurationSec),
      };
    });
  }

  let files = opts.inputs;
  if (files.length === 0) {
    if (!fs.existsSync(opts.framesDir)) {
      throw new Error(
        `Frames directory not found: ${opts.framesDir}. Capture PNGs or pass --manifest / positional PNG paths.`
      );
    }
    const entries = await fsp.readdir(opts.framesDir, { withFileTypes: true });
    files = entries
      .filter((e) => e.isFile() && /\.(png|jpe?g|webp)$/i.test(e.name))
      .map((e) => path.join(opts.framesDir, e.name))
      .sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
  }

  if (files.length === 0) {
    throw new Error(`No PNG/image frames found in ${opts.framesDir}`);
  }

  for (const filePath of files) {
    if (!fs.existsSync(filePath)) {
      throw new Error(`Input frame not found: ${filePath}`);
    }
  }

  return files.map((filePath, idx) => {
    const chapter = DEFAULT_CHAPTERS[idx] ?? {
      title: `Sonora Showcase (${idx + 1})`,
      subtitle: path.basename(filePath, path.extname(filePath)),
      durationSec: opts.slideDurationSec,
    };
    return {
      filePath,
      title: chapter.title,
      subtitle: chapter.subtitle,
      durationSec: opts.manifestPath
        ? opts.slideDurationSec
        : chapter.durationSec || opts.slideDurationSec,
    };
  });
}

export function buildFilterComplex({
  slideCount,
  durations,
  fadeSec,
  fps,
  boldFontPath,
  regularFontPath,
}) {
  const effectiveFade = slideCount > 1 ? Math.min(fadeSec, ...durations.map((d) => d * 0.45)) : 0;
  const lines = [];

  for (let i = 0; i < slideCount; i += 1) {
    const titleFile = `${SANDBOX_CAPTIONS_DIR}/slide_${i}_title.txt`;
    const subFile = `${SANDBOX_CAPTIONS_DIR}/slide_${i}_sub.txt`;
    const badgeFile = `${SANDBOX_CAPTIONS_DIR}/slide_${i}_badge.txt`;
    const chain = [
      `[${i}:v]scale=1920:1080:force_original_aspect_ratio=decrease`,
      `pad=1920:1080:(ow-iw)/2:(oh-ih)/2:color=#0A0A0E`,
      `setsar=1`,
      `fps=${fps}`,
      `format=yuv420p`,
      // Clean lower-third backdrop pill
      `drawbox=x=96:y=936:w=1728:h=112:color=0x0B0B10@0.82:t=fill`,
      `drawbox=x=96:y=936:w=1728:h=2:color=0xFFFFFF@0.16:t=fill`,
      // Section index badge on the right
      `drawtext=fontfile=${boldFontPath}:textfile=${badgeFile}:fontsize=18:fontcolor=0xFA243C:x=1792-tw:y=962`,
      // Section title & subtitle
      `drawtext=fontfile=${boldFontPath}:textfile=${titleFile}:fontsize=30:fontcolor=0xFFFFFF:x=132:y=956`,
      `drawtext=fontfile=${regularFontPath}:textfile=${subFile}:fontsize=20:fontcolor=0xC7C7D1:x=132:y=1002`,
    ];
    lines.push(`${chain.join(",")}[s${i}];`);
  }

  let finalLabel = "s0";
  let totalDuration = durations[0];

  if (slideCount > 1) {
    let prevLabel = "s0";
    let cumulative = durations[0];

    for (let i = 1; i < slideCount; i += 1) {
      const offset = Math.max(0.1, cumulative - effectiveFade * i);
      const outLabel = i === slideCount - 1 ? "xfinal" : `xf${i}`;
      lines.push(
        `[${prevLabel}][s${i}]xfade=transition=fade:duration=${effectiveFade.toFixed(3)}:offset=${offset.toFixed(3)}[${outLabel}];`
      );
      prevLabel = outLabel;
      cumulative += durations[i];
    }

    finalLabel = "xfinal";
    totalDuration = cumulative - effectiveFade * (slideCount - 1);
  }

  const fadeOutStart = Math.max(0.2, totalDuration - 0.5);
  lines.push(
    `[${finalLabel}]fade=t=in:st=0:d=0.35,fade=t=out:st=${fadeOutStart.toFixed(3)}:d=0.5,format=yuv420p[vout]`
  );

  return {
    filterScript: lines.join(""),
    totalDuration,
    effectiveFade,
  };
}

async function runChecked(sandbox, params, label) {
  const res = await sandbox.runCommand(params);
  if (res.exitCode !== 0) {
    const stderr = await res.stderr();
    const stdout = await res.stdout();
    throw new Error(
      `${label} failed (exit ${res.exitCode}):\n${stderr || stdout || "(no output)"}`
    );
  }
  return res;
}

async function ensureFfmpegAndFonts(sandbox) {
  const check = await sandbox.runCommand({
    cmd: "bash",
    args: [
      "-lc",
      "command -v ffmpeg >/dev/null 2>&1 && fc-match -f '%{file}' 'Sans:bold' >/dev/null 2>&1",
    ],
  });

  if (check.exitCode !== 0) {
    console.log("[sandbox] Installing ffmpeg and DejaVu fonts...");
    await runChecked(
      sandbox,
      { cmd: "apt-get", args: ["update"], sudo: true },
      "apt-get update"
    );
    await runChecked(
      sandbox,
      {
        cmd: "apt-get",
        args: ["install", "-y", "ffmpeg", "fontconfig", "fonts-dejavu-core"],
        sudo: true,
      },
      "apt-get install ffmpeg"
    );
  }

  const fontProbe = await runChecked(
    sandbox,
    {
      cmd: "bash",
      args: [
        "-lc",
        [
          "BOLD=$(fc-match -f '%{file}' 'DejaVu Sans:bold' 2>/dev/null || echo /usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf)",
          "REG=$(fc-match -f '%{file}' 'DejaVu Sans:regular' 2>/dev/null || echo /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf)",
          "printf '%s\\n%s\\n' \"$BOLD\" \"$REG\"",
        ].join("; "),
      ],
    },
    "probe fonts"
  );

  const [boldFontPath, regularFontPath] = (await fontProbe.stdout())
    .trim()
    .split(/\r?\n/);
  return { boldFontPath, regularFontPath };
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (opts.help) {
    printUsage();
    return;
  }

  const auth = inspectVercelAuthReadiness();
  if (opts.checkAuth) {
    console.log(JSON.stringify(auth, null, 2));
    if (!auth.ready) {
      console.error(
        [
          "Vercel Sandbox auth is NOT ready for non-interactive execution.",
          "Fix with either:",
          "  1. Run `npx vercel link` and `npx vercel env pull` (sets VERCEL_OIDC_TOKEN in .env.local), OR",
          "  2. Set VERCEL_TOKEN, VERCEL_TEAM_ID, and VERCEL_PROJECT_ID in your environment.",
        ].join("\n")
      );
      process.exitCode = 2;
    }
    return;
  }

  if (!auth.ready) {
    throw new Error(
      [
        "Vercel Sandbox credentials not ready.",
        `Status: mode=${auth.mode}, hasOidcToken=${auth.hasOidcToken}, hasCliAuthFile=${auth.hasCliAuthFile}, isInteractiveTty=${auth.isInteractiveTty}.`,
        "Run `npx vercel link && npx vercel env pull`, or export VERCEL_TOKEN + VERCEL_TEAM_ID + VERCEL_PROJECT_ID.",
      ].join(" ")
    );
  }

  const slides = await resolveSlides(opts);
  console.log(`[showcase] Preparing ${slides.length} slide(s) for 1080p render...`);

  let sandbox;
  try {
    sandbox = await Sandbox.create({
      ...buildSandboxAuthParams(auth),
      resources: { vcpus: 4 },
      timeout: 10 * 60 * 1000,
      persistent: false,
      tags: { app: "sonora", task: "showcase-video" },
    });
    console.log(`[sandbox] Created sandbox: ${sandbox.name}`);

    await sandbox.mkDir(SANDBOX_FRAMES_DIR);
    await sandbox.mkDir(SANDBOX_CAPTIONS_DIR);

    const { boldFontPath, regularFontPath } = await ensureFfmpegAndFonts(sandbox);

    const filesToUpload = [];
    for (let i = 0; i < slides.length; i += 1) {
      const slide = slides[i];
      const ext = path.extname(slide.filePath) || ".png";
      const remoteImg = `${SANDBOX_FRAMES_DIR}/slide_${i}${ext}`;
      slide.remoteImg = remoteImg;
      filesToUpload.push(
        { path: remoteImg, content: await fsp.readFile(slide.filePath) },
        {
          path: `${SANDBOX_CAPTIONS_DIR}/slide_${i}_title.txt`,
          content: Buffer.from(slide.title, "utf8"),
        },
        {
          path: `${SANDBOX_CAPTIONS_DIR}/slide_${i}_sub.txt`,
          content: Buffer.from(slide.subtitle, "utf8"),
        },
        {
          path: `${SANDBOX_CAPTIONS_DIR}/slide_${i}_badge.txt`,
          content: Buffer.from(
            `SONORA  •  ${String(i + 1).padStart(2, "0")} / ${String(slides.length).padStart(2, "0")}`,
            "utf8"
          ),
        }
      );
    }

    const { filterScript, totalDuration } = buildFilterComplex({
      slideCount: slides.length,
      durations: slides.map((s) => s.durationSec),
      fadeSec: opts.fadeDurationSec,
      fps: opts.fps,
      boldFontPath,
      regularFontPath,
    });

    console.log(`[sandbox] Uploading ${slides.length} frames and captions...`);
    await sandbox.writeFiles(filesToUpload);

    const ffmpegArgs = ["-y"];
    for (const slide of slides) {
      ffmpegArgs.push(
        "-loop",
        "1",
        "-t",
        slide.durationSec.toFixed(3),
        "-i",
        slide.remoteImg
      );
    }
    ffmpegArgs.push(
      "-filter_complex",
      filterScript,
      "-map",
      "[vout]",
      "-c:v",
      "libx264",
      "-preset",
      "medium",
      "-crf",
      "18",
      "-pix_fmt",
      "yuv420p",
      "-movflags",
      "+faststart",
      "-t",
      totalDuration.toFixed(3),
      SANDBOX_OUT_PATH
    );

    console.log(
      `[sandbox] Rendering 1080p MP4 (${totalDuration.toFixed(1)}s @ ${opts.fps}fps)...`
    );
    await runChecked(
      sandbox,
      { cmd: "ffmpeg", args: ffmpegArgs, stdout: process.stdout, stderr: process.stderr },
      "ffmpeg encode"
    );

    const localOut = await sandbox.downloadFile(
      { path: SANDBOX_OUT_PATH },
      { path: opts.outputPath },
      { mkdirRecursive: true }
    );
    if (!localOut) {
      throw new Error(`Failed to download output video from ${SANDBOX_OUT_PATH}`);
    }

    const stat = await fsp.stat(localOut);
    console.log(
      `[showcase] Done: ${localOut} (${(stat.size / (1024 * 1024)).toFixed(2)} MB)`
    );
  } catch (error) {
    if (error instanceof APIError) {
      console.error("[sandbox] API error:", error.message, error.response?.status);
    } else if (error instanceof StreamError) {
      console.error("[sandbox] Stream error:", error.message);
    }
    throw error;
  } finally {
    if (sandbox) {
      console.log(`[sandbox] Stopping sandbox ${sandbox.name}...`);
      await sandbox.stop();
    }
  }
}

const isEntrypoint =
  process.argv[1] && path.resolve(process.argv[1]) === path.resolve(__filename);
if (isEntrypoint) {
  main().catch((err) => {
    console.error("[showcase] Error:", err instanceof Error ? err.message : err);
    process.exit(1);
  });
}
