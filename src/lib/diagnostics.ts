export interface DiagnosticEntry {
  timestamp: string;
  source: "toast" | "runtime" | "promise";
  title: string;
  detail?: string;
}

const MAX_ENTRIES = 40;
const entries: DiagnosticEntry[] = [];
export const GITHUB_ISSUES_NEW_URL = "https://github.com/notanlee/sonora/issues/new";

export function sanitizeSensitiveText(input: string): string {
  return input
    .replace(/Bearer\s+[A-Za-z0-9\-._~+/]+=*/gi, "Bearer [REDACTED]")
    .replace(/eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{6,}/g, "[JWT_REDACTED]")
    .replace(
      /(media[-_]?user[-_]?token|authorization|cookie|x-apple-music-user-token)\s*[:=]\s*[^\s,;]+/gi,
      "$1=[REDACTED]"
    );
}

export function recordDiagnosticError(
  source: DiagnosticEntry["source"],
  title: string,
  detail?: string
): void {
  const entry: DiagnosticEntry = {
    timestamp: new Date().toISOString(),
    source,
    title: sanitizeSensitiveText(title).slice(0, 300),
    detail: detail ? sanitizeSensitiveText(detail).slice(0, 1200) : undefined,
  };
  entries.push(entry);
  if (entries.length > MAX_ENTRIES) {
    entries.splice(0, entries.length - MAX_ENTRIES);
  }
}

export function getDiagnosticEntries(): DiagnosticEntry[] {
  return [...entries];
}

export function clearDiagnosticEntries(): void {
  entries.length = 0;
}

export function formatDiagnosticReport(
  focus?: { title: string; detail?: string },
  appVersion?: string
): string {
  const version = appVersion || "0.1.0";
  const ua = typeof navigator !== "undefined" ? navigator.userAgent : "unknown";
  const route =
    typeof window !== "undefined" ? window.location.hash || window.location.pathname : "";

  const lines: string[] = [
    `Sonora Bug Report Diagnostics`,
    `Version: v${version}`,
    `Generated: ${new Date().toISOString()}`,
    `Route: ${route || "#/"}`,
    `Environment: ${ua}`,
  ];

  if (focus) {
    lines.push("", "--- Highlighted Error ---");
    lines.push(`Title: ${sanitizeSensitiveText(focus.title)}`);
    if (focus.detail) {
      lines.push(`Detail: ${sanitizeSensitiveText(focus.detail)}`);
    }
  }

  lines.push("", `--- Recent Error Log (${entries.length}) ---`);
  if (entries.length === 0) {
    lines.push("No recent errors captured in this session.");
  } else {
    for (const item of entries.slice().reverse()) {
      lines.push(`[${item.timestamp}] (${item.source}) ${item.title}`);
      if (item.detail) {
        lines.push(`  ${item.detail}`);
      }
    }
  }

  lines.push(
    "",
    "--- When & How to Report a Bug ---",
    "1. Report bugs when a playback, sync, lyrics, or UI error repeats after retrying, or if an action freezes/crashes.",
    "2. Do not report transient offline disconnects or normal Apple Music account sign-in prompts unless signing in keeps failing.",
    `3. Paste this log into a new GitHub Issue: ${GITHUB_ISSUES_NEW_URL}`
  );

  return lines.join("\n");
}

export function buildBugReportUrl(
  title: string,
  detail?: string,
  appVersion?: string
): string {
  const cleanTitle = `[Bug] ${sanitizeSensitiveText(title).slice(0, 100)}`;
  const body = [
    `### What happened`,
    detail ? sanitizeSensitiveText(detail).slice(0, 800) : "_Describe what you clicked or expected to happen._",
    "",
    `### Steps to reproduce`,
    `1. `,
    `2. `,
    "",
    `### Diagnostics (tokens redacted)`,
    "```text",
    formatDiagnosticReport({ title, detail }, appVersion).slice(0, 2600),
    "```",
  ].join("\n");

  const params = new URLSearchParams({
    title: cleanTitle,
    body,
  });
  return `${GITHUB_ISSUES_NEW_URL}?${params.toString()}`;
}
