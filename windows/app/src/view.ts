// The shapes Rust sends (limita-core `view.rs`); the webview only renders them.

export type Service = "claude" | "codex" | "deepseek" | "zai-coding" | "zai-api"
  | "qwen-coding" | "qwen-token" | "qwen-api" | "opencode-go" | "opencode-api" | "openrouter";

export function providerUsesSettings(service: Service): boolean {
  return service !== "claude" && service !== "codex" && service !== "deepseek";
}

export function reportsSpending(service: Service): boolean {
  return service === "deepseek" || service === "openrouter" || service.endsWith("-api");
}

export type Level = "normal" | "warning" | "critical";
export type Tone = "accent" | "accentSoft" | "share" | "unlimited" | "warning" | "critical";
export type Mode = "hidden" | "pill" | "dashboard";

/** Revisions identify a particular presentation, including its target monitor. */
export interface Presentation {
  revision: number;
  mode: Mode;
  workWidth: number | null;
  workHeight: number | null;
  takesFocus: boolean;
}

export interface UpdateView {
  version: string | null;
  installing: boolean;
  checking: boolean;
  error: string | null;
}

/** The winter look (`holiday.rs`): out of season there is neither snow nor its button. */
export interface Holiday {
  inSeason: boolean;
  enabled: boolean;
}

export interface Current extends Presentation {
  version: string;
  providersAtOnce: number | null;
  hoverPill: boolean;
  floating: boolean;
  holiday: Holiday;
  view: PanelView;
  update: UpdateView;
}

export interface Meter {
  /** Group within the service. Two windows for one model can share the same key. */
  foldKey: string | null;
  title: string;
  value: string;
  /** Dollars beside the value, e.g. "$163.05 OF $250.00". */
  amount: string | null;
  fill: number;
  tone: Tone;
  /** The first part of the fill in the "share" tone: Fable's share of the weekly limit. */
  highlight: number | null;
  caption: string;
}

export interface BalanceHeadline {
  title: string;
  value: string;
  fraction: number | null;
  amount: string | null;
  caption: string | null;
}

export interface ServiceView {
  id: Service;
  name: string;
  level: Level | null;
  stale: boolean;
  status: string;
  setupMessage: string | null;
  meters: Meter[];
  foldedMeters: string[];
  balanceHeadline: BalanceHeadline | null;
  /** Claude's credits as meters, in rows after the limits. */
  credits: Meter[];
  details: { label: string; value: string }[];
  /** The newest limit reset, under the details. */
  reset: ResetLine | null;
  updated: string | null;
  error: string | null;
  message: string | null;
}

/** "RESET FOR EVERYONE · 5 HOURS AGO", with the tracker's credit under it. */
export interface ResetLine {
  title: string;
  /** "DATA: CODEX-RESET.COM"; null for resets Limita noticed itself. */
  credit: string | null;
  /** Whether clicking the title opens the announcement. */
  hasLink: boolean;
}

export interface PanelView {
  services: ServiceView[];
  /** `inSettings`: connected in Settings, where the API key is entered (DeepSeek). */
  connect: { id: Service; label: string; inSettings: boolean }[];
  isRefreshing: boolean;
  pill: { id: Service; level: Level | null; stale: boolean; label: string }[];
  longestResetText: string;
  /** The header badge while a connected service is in its peak hours. */
  primeTime: PrimeTimeNotice | null;
}

/** `strong`, when set, starts the first line in bold; `title` follows it. */
export interface PrimeTimeNotice {
  strong: string | null;
  title: string;
  detail: string;
}

/** The activity panel under the dashboard (limita-core `activity.rs`). */
export type Period = "week" | "month" | "all";

export interface ActivityPanel {
  loading: boolean;
  expanded: boolean;
  period: Period;
  grids: ActivityGrid[];
  spending: SpendingGrid[];
}

export interface ActivityGrid {
  id: Service;
  /** row: the last 7 days; calendar: 5 weeks from Monday; weeks: a column per week. */
  layout: "row" | "calendar" | "weeks";
  /** `cells[row][column]`; `null` after today. */
  cells: (ActivityDay | null)[][];
  columnLabels: (string | null)[];
  rowLabels: (string | null)[];
  /** The period summary, three tiles to a row. */
  summary: { label: string; value: string }[];
  /** Shown instead of the graph, for a service without local logs (DeepSeek). */
  message: string | null;
}

export interface ActivityDay {
  key: string;
  /** 0 for no activity, 1...4 for the four shades. */
  level: number;
  label: string;
  /** Formatted value for the chip over a hovered day. */
  chip: string;
}

export interface SpendingGrid {
  grid: ActivityGrid;
  /** The same days counted in tokens, for providers that report them. */
  tokenGrid: ActivityGrid | null;
  history: {
    currency: string;
    estimated: boolean;
    days: Record<string, Record<string, number>>;
    tokens?: Record<string, Record<string, number>>;
  } | null;
}
