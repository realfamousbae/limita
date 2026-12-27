import type { Page } from "@playwright/test";
import { reportsSpending, type ActivityGrid, type ActivityPanel, type Current, type Meter, type Service, type ServiceView } from "../src/view";

const names: Record<Service, string> = {
  claude: "Claude", codex: "Codex", deepseek: "DeepSeek", "zai-coding": "Z.ai Coding Plan", "zai-api": "Z.ai API",
  "qwen-coding": "Qwen Coding Plan", "qwen-token": "Qwen Token Plan", "qwen-api": "Qwen API",
  "opencode-go": "OpenCode Go", "opencode-api": "OpenCode API", openrouter: "OpenRouter",
};

export const services = Object.keys(names) as Service[];

function meter(title: string, value: number, foldKey: string | null = null): Meter {
  return {
    title, foldKey, value: `${value}%`, fill: value / 100, tone: "accentSoft", highlight: null,
    amount: null, caption: "RESETS IN 2 HOURS 35 MIN",
  };
}

export function card(id: Service): ServiceView {
  const limits = id === "codex" ? [meter("5 HOURS LEFT", 79), meter("7 DAYS LEFT", 58)]
    : [meter("5 HOURS USED", 28), meter("7 DAYS USED", 45)];
  if (id === "claude") limits.push(meter("FABLE 5 HOURS USED", 18, "FABLE"), meter("FABLE 7 DAYS USED", 25, "FABLE"));
  const balance = reportsSpending(id);
  return {
    id, name: names[id], level: "normal", stale: false, status: "LIVE DATA", setupMessage: null,
    meters: balance ? [] : limits, foldedMeters: [], credits: id === "claude" ? [meter("CREDITS USED", 60, "CREDITS")] : [],
    balanceHeadline: balance ? { title: "BALANCE LEFT", value: "$52.30", fraction: 0.52, amount: null, caption: "ABOUT 42 DAYS LEFT" } : null,
    details: balance ? [{ label: "SPENT TODAY", value: "$1.24" }, { label: "THIS MONTH", value: "$24.12" }] : [],
    reset: null, updated: "UPDATED JUST NOW", error: null, message: null,
  };
}

function activityGrid(id: Service): ActivityGrid {
  const days = Array.from({ length: 7 }, (_, index) => ({
    key: `2026-12-0${index + 1}`, level: index % 4 + 1, chip: reportsSpending(id) ? "$1.24" : "1,245",
    label: `DEC ${index + 1}, 2026`,
  }));
  return {
    id, layout: "row", cells: [days], columnLabels: ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"],
    rowLabels: [null], summary: [{ label: reportsSpending(id) ? "TOTAL COST" : "TOTAL TOKENS", value: reportsSpending(id) ? "$8.68" : "8,715" }],
    message: null,
  };
}

type Args = Record<string, unknown>;
interface Shell {
  current: Current;
  activity: ActivityPanel;
  calls: { name: string; args: Args }[];
  emit: (event: string, payload?: unknown) => void;
  saveError: string | null;
  failConnection: boolean;
  pauseCurrent: boolean;
  resume?: () => void;
}

declare global {
  interface Window { shell: Shell }
}

/** Real Vite pages, synthetic Rust snapshots. Never start the app, read user data
 * or contact a provider. Expose the event bridge only in this test context. */
export async function mockShell(page: Page, initial: Partial<Current> = {}, entries: (Service | ServiceView)[] = services) {
  const cards = entries.map((entry) => typeof entry === "string" ? card(entry) : entry);
  const enabled = cards.map(({ id }) => id);
  const current: Current = {
    mode: "dashboard", revision: 1, workHeight: 900, workWidth: 1200, takesFocus: true,
    version: "0.30.0", floating: false, holiday: { inSeason: false, enabled: true }, providersAtOnce: 2, hoverPill: true,
    update: { checking: false, installing: false, version: null, error: null },
    view: {
      services: cards, isRefreshing: false, longestResetText: "RESETS IN 6 DAYS 23 HOURS 59 MIN",
      connect: [], pill: enabled.map((id) => ({ id, level: "normal", stale: false, label: reportsSpending(id) ? "$52.30" : "5h 28% used" })),
      primeTime: { strong: null, title: "PRIME TIME", detail: "LIMITS BURN FASTER" },
    },
    ...initial,
  };
  const grids = enabled.map(activityGrid);
  const activity: ActivityPanel = {
    expanded: false, loading: false, period: "week", grids,
    spending: grids.filter(({ id }) => reportsSpending(id)).map((grid) => ({
      grid,
      tokenGrid: grid.id === "openrouter" ? {
        ...grid, summary: [{ label: "TOTAL TOKENS", value: "21,000" }],
        cells: grid.cells.map((row) => row.map((day) => day && { ...day, chip: "3,000" })),
      } : null,
      history: {
        currency: "USD", estimated: false,
        ...(grid.id === "openrouter" && { tokens: Object.fromEntries(grid.cells[0].map((day) => [day!.key, { "Model A": 1000, "Model B": 2000 }])) }),
        days: Object.fromEntries(grid.cells[0].map((day, i) => [day!.key, { "Model A": (i + 1) / 10, "Model B": 1.24 - (i + 1) / 10 }])),
      },
    })),
  };
  const providers = services.map((id) => ({
    id, name: names[id], enabled: enabled.includes(id), status: enabled.includes(id) ? "Connected" : "Not connected",
    failed: false, interval: null, setupMessage: null,
  }));
  await page.addInitScript(({ current, activity, providers }) => {
    const listeners = new Map<string, (event: { payload: unknown }) => void>();
    const shell: Shell = {
      current, activity, calls: [], saveError: null, failConnection: false, pauseCurrent: false,
      emit(event, payload) { listeners.get(event)?.({ payload: structuredClone(payload) }); },
    };
    window.shell = shell;
    const original = structuredClone(current.view.services);
    Object.assign(window, { __TAURI_INTERNALS__: {
      transformCallback: (handler: unknown) => handler,
      async invoke(name: string, args: Args = {}) {
        if (name === "plugin:event|listen") {
          listeners.set(String(args.event), args.handler as (event: { payload: unknown }) => void);
          return listeners.size;
        }
        shell.calls.push({ name, args: name === "connect_provider" ? { service: args.service } : args });
        switch (name) {
          case "current": {
            const snapshot = structuredClone(current);
            if (shell.pauseCurrent) await new Promise<void>((resolve) => { shell.resume = resolve; });
            return snapshot;
          }
          case "set_meter_collapsed": {
            if (shell.saveError) throw new Error(shell.saveError);
            const card = current.view.services.find(({ id }) => id === args.service)!;
            const source = original.find(({ id }) => id === args.service)!;
            const key = String(args.name);
            card.foldedMeters = card.foldedMeters.filter((name) => name !== key);
            if (args.collapsed) card.foldedMeters.push(key);
            card.meters = source.meters.filter(({ foldKey }) => !foldKey || !card.foldedMeters.includes(foldKey));
            card.credits = source.credits.filter(({ foldKey }) => !foldKey || !card.foldedMeters.includes(foldKey));
            shell.emit("view", current.view);
            break;
          }
          case "set_activity_expanded": activity.expanded = Boolean(args.expanded); return structuredClone(activity);
          case "set_activity_period": activity.period = args.period as ActivityPanel["period"]; return structuredClone(activity);
          case "activity":
          case "activity_for_weeks": return structuredClone(activity);
          case "settings_state": return {
            providersAtOnce: current.providersAtOnce, providers, saveError: shell.saveError,
            general: { launchAtLogin: false, hoverPill: true, floating: false, holiday: current.holiday, resetNotifications: true, balanceAlerts: true },
            deepseek: { lowBalance: null, keyHint: null, fake: true, currency: "USD" },
            shortcuts: [{ id: "dashboard", title: "Dashboard", text: "Ctrl+Alt+L", off: false, failed: false, isDefault: true, defaultText: "Ctrl+Alt+L" }],
            updates: { ...current.update, available: current.update.version, version: current.version, autoCheck: true, status: "Checked just now" },
          };
          case "set_holiday_decor":
            current.holiday.enabled = Boolean(args.enabled);
            shell.emit("holiday", current.holiday);
            break;
          case "connect_provider":
            shell.emit("settings-changed");
            if (shell.failConnection) throw new Error("Please check your connection");
            break;
        }
      },
    } });
  }, { current, activity, providers });
}
