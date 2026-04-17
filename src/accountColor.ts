import type { Account } from "./api";

// Muted, warm-paper-friendly hues. Each color is toned down from its
// Tailwind-500 equivalent so it sits on cream without shouting. First two
// are blue and red on purpose -- the most common "two-inbox" setup reads
// at a glance.
export const ACCOUNT_PALETTE = [
  "#3a6591", // navy blue
  "#b8342e", // brick red
  "#c2410c", // burnt orange (paper accent)
  "#4a7f5f", // sage green
  "#c99b2c", // ochre / amber
  "#a94a72", // mauve
  "#3f7a80", // muted teal
  "#7a6e2d", // dark olive
] as const;

/**
 * Stable color for an account, assigned by its position in the
 * added-at-ordered accounts list rather than its raw row id -- account ids
 * can skip when the user removes and re-adds an account, so the raw-id
 * mapping jumps colors around unexpectedly. Position order keeps color #1
 * on the first inbox linked, regardless of database churn.
 */
export function accountColor(accountId: number, accounts: Account[]): string {
  const idx = accounts.findIndex((a) => a.id === accountId);
  const slot = idx >= 0 ? idx : accountId;
  return ACCOUNT_PALETTE[Math.abs(slot) % ACCOUNT_PALETTE.length];
}

export function accountInitial(email: string): string {
  const local = email.split("@")[0] ?? email;
  return (local[0] ?? "?").toUpperCase();
}

export function accountAlias(email: string): string {
  return email.split("@")[0] ?? email;
}
