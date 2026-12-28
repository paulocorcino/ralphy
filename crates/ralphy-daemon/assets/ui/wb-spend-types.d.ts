/* ---------------------------------------------------------------------------
   The documents `wb-spend.ts` folds, and the records of its Ledger pane, as the
   daemon sends them. Types only: the build skips a `.d.ts` file, so a module
   imports from here with `import type`.
   --------------------------------------------------------------------------- */

// The documents this module folds, as the daemon sends them (spend.rs and its
// modules). Every field is optional: a daemon of an older build sends fewer,
// and each read here has its default.
/** The `/api/spend` summary document (`SpendSummary`). */
export type SpendDoc = {
  project?: string;
  usd?: number | null;
  floor?: boolean;
  tokens?: Tokens;
  unpriced?: Unpriced;
  period?: { key?: string; label?: string; since?: string | null };
  deliveries?: Delivery[];
  deliveries_truncated?: number;
  overhead?: Overhead;
  kpis?: Kpis;
  models?: ModelRow[];
  activity?: ActivityDay[];
};
/** The summary's token meter (`TokenMeter`). */
type Tokens = {
  total?: number;
  parts?: {
    key: string;
    glyph?: string;
    name?: string;
    tokens: number;
    share?: number;
  }[];
};
/** The `unpriced` part of the summary (`Unpriced`). */
type Unpriced = {
  tokens?: number;
  share?: number;
  priced?: number;
  priced_share?: number;
  causes?: { key: string; tokens?: number; share?: number }[];
  unmetered_sessions?: number;
};
/** One delivery row (`DeliveryRow`). */
type Delivery = {
  issue: number;
  usd?: number | null;
  floor?: boolean;
  attempts?: number;
  tokens?: number;
  share?: number;
};
/** What the summary spent outside the deliveries (`Overhead`). */
type Overhead = {
  deliveries_usd?: number | null;
  deliveries_floor?: boolean;
  interactive_usd?: number | null;
  interactive_floor?: boolean;
  interactive_sessions?: number;
  consolidation_usd?: number | null;
  consolidation_floor?: boolean;
};
/** The headline figures (`Kpis`). */
type Kpis = {
  deliveries?: number;
  cost_per_delivery_median?: number | null;
  cost_per_delivery_mean?: number | null;
  cost_per_delivery_floor?: boolean;
  retry_burn_share?: number | null;
  retry_burn_floor?: boolean;
  cache_hit_share?: number | null;
};
/** One model row (`ModelRow`). */
type ModelRow = {
  model: string;
  usd?: number | null;
  floor?: boolean;
  share?: number;
  tokens?: number;
  priced?: boolean;
};
/** One day of the activity band (`ActivityDay`). */
type ActivityDay = {
  date: string;
  /** `null` when the day has volume and none of it has a price. */
  usd?: number | null;
  floor?: boolean;
  usd_share?: number;
  deliveries: number;
  deliveries_share?: number;
};
/** One run record of the `/api/usage` ledger, or one interactive record. */
export type SpendRecord = {
  daemon_id?: string;
  issue?: number;
  phase?: string;
  agent?: string;
  model?: string;
  outcome?: string;
  actor_name?: string;
  actor_email?: string;
  ralphy_version?: string;
  ts?: string;
  first_ts?: string;
  last_ts?: string;
  /** The four counts, or `null` when the vendor keeps no count. */
  tokens?: { [part: string]: number | null | undefined } | null;
  lower_bound?: boolean;
  unpriced_cause?: string;
};
/** A peer whose usage did not arrive (`/api/usage` `missing`). */
export type MissingUsage = { daemon_id: string; environment: string; why: string };
/** An issue of the board, for a delivery's title. */
export type TitledIssue = { number: number; title?: string };
