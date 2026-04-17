// Stable per-account color assigned by position in the palette indexed
// by (account.id % palette.length). Keeps the same color across sessions
// as long as a given account row isn't deleted and re-added.

export const ACCOUNT_PALETTE = [
  "#3b82f6", // blue
  "#c2410c", // burnt orange
  "#10b981", // emerald
  "#a855f7", // purple
  "#eab308", // amber
  "#ec4899", // pink
  "#14b8a6", // teal
  "#f97316", // orange
] as const;

export function accountColor(accountId: number): string {
  const idx = Math.abs(accountId) % ACCOUNT_PALETTE.length;
  return ACCOUNT_PALETTE[idx];
}

export function accountInitial(email: string): string {
  const local = email.split("@")[0] ?? email;
  return (local[0] ?? "?").toUpperCase();
}

export function accountAlias(email: string): string {
  return email.split("@")[0] ?? email;
}
