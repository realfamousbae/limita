// Renders what Rust sends and reports the size it needs; Rust sizes and places the
// window (see `panel.rs`).

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { icons } from "./icons";
import { capPill, SNOW_ROOM, snowOff, snowOn } from "./snow";
import { providerUsesSettings, reportsSpending } from "./view";
import type { ActivityDay, ActivityGrid, ActivityPanel, Current, Holiday, Meter, Mode, PanelView, Period, Presentation, PrimeTimeNotice, ServiceView, SpendingGrid, UpdateView } from "./view";

let mode: Mode = "hidden";
let revision = -1;
let workHeight: number | null = null;
let view: PanelView | null = null;
let hoverPill = true;
/** The dashboard floats where the user drags it (see `Panel::set_floating`). */
let floating = false;
let holiday: Holiday = { inSeason: false, enabled: false };
/** A newer Limita, when GitHub has one (see `updater.rs`). */
let update: UpdateView = { version: null, checking: false, installing: false, error: null };
let version = "";
/** The update button is spelled out for `ANNOUNCE_MS` the first time the dashboard shows
 *  a version after launch. */
const ANNOUNCE_MS = 8000;
let announced: { version: string; at: number } | null = null;
let reported = "";
let activity: ActivityPanel = { expanded: false, loading: false, period: "all", grids: [], spending: [] };
type ChartMode = "tokens" | "models" | "money";
const chartModes = new Map<ServiceView["id"], ChartMode>();
let providersAtOnce: number | null = null;
let workWidth: number | null = null;
let columnWidth = 0;
const navigationWidth = 24;
let firstProvider: ServiceView["id"] | undefined;
let providerOrder: ServiceView["id"][] = [];
let slide: { step: number; target: ServiceView["id"]; animations: Animation[] } | null = null;
const pendingSteps: number[] = [];
const reduceMotion = matchMedia("(prefers-reduced-motion: reduce)");
let shownWeeks = 0;
let activityPending = false;
let meterError: string | null = null;
let resizeTimer: ReturnType<typeof setTimeout> | undefined;
/** The day under the cursor, kept across re-renders. */
let hovered: { service: ServiceView["id"]; day: ActivityDay } | null = null;

const app = document.getElementById("app")!;

function actionButton(id: string, title: string, className: string, content: Node, action: () => void): HTMLButtonElement {
  const button = el("button", className, content) as HTMLButtonElement;
  button.id = id;
  button.title = title;
  button.setAttribute("aria-label", title);
  button.addEventListener("click", action);
  return button;
}

/** Builds an element; strings become text, so nothing from Rust is parsed as HTML. */
function el(tag: string, className = "", ...children: (Node | string | null | false)[]): HTMLElement {
  const node = document.createElement(tag);
  if (className) node.className = className;
  for (const child of children) {
    if (child === null || child === false) continue;
    node.append(child);
  }
  return node;
}

function icon(name: keyof typeof icons, className = ""): HTMLElement {
  const node = el("span", `icon ${className}`);
  node.innerHTML = icons[name];
  return node;
}

function dot(level: string | null, stale: boolean): HTMLElement {
  return el("span", `dot ${level ?? "none"}${stale ? " stale" : ""}`);
}

/** The service's logo; sources in assets/design/, copies via scripts/sync-assets.sh. */
function logo(service: ServiceView["id"]): HTMLElement {
  if (providerUsesSettings(service)) return el("span", "provider-glyph", reportsSpending(service) ? "$" : "◷");
  const img = document.createElement("img");
  img.className = "logo";
  img.src = `/logos/${service}.png`;
  img.alt = "";
  return img;
}

function badge(service: ServiceView["id"], size: "large" | "small" = "large"): HTMLElement {
  return el("span", `badge ${service} ${size}${providerUsesSettings(service) ? " external" : ""}`, logo(service));
}

// MARK: - Pill

function pill(current: PanelView): HTMLElement {
  const node = el("button", "pill");
  node.style.maxWidth = `${availableWidth()}px`;
  node.addEventListener("click", () => invoke("expand"));
  if (current.pill.length === 0) {
    node.append(icon("plus", "muted"), el("span", "", "Connect a service"));
    return node;
  }
  current.pill.slice(0, 5).forEach((item, index) => {
    if (index > 0) node.append(el("span", "pill-divider"));
    node.append(
      el("span", "pill-item", el("span", "pill-icon", logo(item.id)), dot(item.level, item.stale), el("span", "digits", item.label)),
    );
  });
  if (current.pill.length > 5) node.append(el("span", "remaining", `+${current.pill.length - 5}`));
  return node;
}

/** Leave the count readable at high DPI, even when a balance is very long. */
function fitPill(node: HTMLElement, total: number) {
  const items = Array.from(node.querySelectorAll(".pill-item"));
  const more = node.querySelector(".remaining") ?? el("span", "remaining");
  while (items.length > 1 && node.scrollWidth > node.clientWidth) {
    const item = items.pop()!;
    item.previousElementSibling?.remove();
    item.remove();
    more.textContent = `+${total - items.length}`;
    node.append(more);
  }
  if (items.length === 1 && node.scrollWidth > node.clientWidth) node.classList.add("clipped");
}

// MARK: - Dashboard

/** Kept above the dashboard for the snow lying on it. */
function snowRoom() {
  return holiday.inSeason && mode === "dashboard" ? SNOW_ROOM : 0;
}

function availableWidth() {
  return Math.max(1, (workWidth ?? screen.availWidth) - 24);
}

function visibleProviderCount(connected: number): number {
  const available = availableWidth();
  const requested = Math.min(connected, providersAtOnce ?? connected);
  const fit = (rails: number) => Math.floor((available - 2 - rails + 1) / (columnWidth + 1));
  const rails = connected > Math.min(requested, fit(0)) ? 2 * navigationWidth : 0;
  return Math.min(requested, Math.max(1, fit(rails)));
}

function reconcileProviders(services: ServiceView[]) {
  const order = services.map(({ id }) => id);
  if (!firstProvider || !order.includes(firstProvider)) {
    const index = firstProvider ? providerOrder.indexOf(firstProvider) : -1;
    const successors = [...providerOrder.slice(index + 1), ...providerOrder.slice(0, Math.max(0, index))];
    firstProvider = successors.find((id) => order.includes(id)) ?? order[0];
  }
  providerOrder = order;
}

function stopSlide() {
  const running = slide;
  slide = null;
  pendingSteps.length = 0;
  running?.animations.forEach((animation) => animation.cancel());
}

function pageProviders(step: number) {
  if (mode !== "dashboard" || !view || visibleProviderCount(view.services.length) >= view.services.length) return;
  if (slide) {
    pendingSteps.push(step);
    return;
  }
  const index = Math.max(0, providerOrder.findIndex((id) => id === firstProvider));
  const target = providerOrder[(index + step + providerOrder.length) % providerOrder.length];
  if (reduceMotion.matches) {
    firstProvider = target;
    render();
    return;
  }
  const running = { step, target, animations: [] as Animation[] };
  slide = running;
  render(false, true);
  const tracks = app.querySelectorAll<HTMLElement>(".provider-viewport .provider-track");
  const viewport = app.querySelector<HTMLElement>(".provider-viewport");
  if (tracks.length && viewport) {
    const stride = (viewport.getBoundingClientRect().width + 1) / visibleProviderCount(providerOrder.length);
    const displaced = `translateX(${-stride}px)`;
    const frames = step === 1 ? [{ transform: "translateX(0)" }, { transform: displaced }]
      : [{ transform: displaced }, { transform: "translateX(0)" }];
    const startTime = document.timeline.currentTime;
    running.animations = Array.from(tracks, (track) => {
      track.inert = true;
      const animation = track.animate(frames, {
        duration: 220, easing: "cubic-bezier(0.33, 1, 0.68, 1)", fill: "both",
      });
      animation.startTime = startTime;
      return animation;
    });
    Promise.all(running.animations.map((animation) => animation.finished)).then(finish, () => {});
  } else {
    finish();
  }

  function finish() {
    if (slide !== running) return;
    firstProvider = running.target;
    slide = null;
    const next = pendingSteps.shift();
    if (next === undefined) render();
    else pageProviders(next);
  }
}

function providerNavigation(step: number): HTMLElement {
  const label = step === 1 ? "Next provider" : "Previous provider";
  const button = el("button", "provider-navigation", icon("chevron"));
  button.id = step === 1 ? "next-provider" : "previous-provider";
  button.title = label;
  button.setAttribute("aria-label", label);
  button.addEventListener("click", () => pageProviders(step));
  return button;
}

function refreshDashboard() {
  if (mode !== "dashboard" || !view?.services.length || view.isRefreshing) return;
  invoke("refresh");
  if (activity.expanded) requestActivity("activity", { force: true });
}

function dashboard(current: PanelView): HTMLElement {
  const refresh = actionButton("refresh", "Refresh (Ctrl+R)", "round", current.isRefreshing ? el("span", "spinner") : icon("refresh"), refreshDashboard);
  refresh.disabled = current.isRefreshing;

  const hover = actionButton("hover-pill", hoverPill ? "Turn off the hover pill" : "Turn on the hover pill",
    `round${hoverPill ? "" : " crossed"}`, icon("cursor"), () => invoke("toggle_hover_pill"));
  hover.setAttribute("aria-pressed", String(hoverPill));

  const pin = actionButton("pin", floating ? "Unpin the floating window" : "Pin as a floating window",
    `round${floating ? "" : " crossed"}`, icon("pin"), () => invoke("toggle_floating"));
  pin.setAttribute("aria-pressed", String(floating));

  const snow = holiday.inSeason && actionButton("holiday", holiday.enabled ? "Turn off the holiday look" : "Turn on the holiday look",
    `round${holiday.enabled ? "" : " crossed"}`, icon("snowflake"), () => invoke("set_holiday_decor", { enabled: !holiday.enabled }));
  if (snow) snow.setAttribute("aria-pressed", String(holiday.enabled));

  const settings = actionButton("settings", "Settings (Ctrl+,)", "round", icon("gear"), () => invoke("open_settings"));

  // Only while a newer version is out: an arrow down to a line, in the healthy green.
  let install: HTMLElement | null = null;
  let announcing = false;
  if (update.version) {
    const glyph = () => (update.installing ? el("span", "spinner") : icon("update"));
    const button = el("button", "round update", glyph());
    button.title = update.installing
      ? `Installing Limita ${update.version}…`
      : update.error
        ? `Update failed: ${update.error}. Click to try again.`
        : `Install Limita ${update.version}`;
    button.id = "install";
    button.setAttribute("aria-label", button.title);
    (button as HTMLButtonElement).disabled = update.installing || update.checking;
    button.addEventListener("click", () => invoke("install_update"));

    // The first time the dashboard shows this version: a capsule growing to the left
    // over the empty header, the round button at its right end. Either installs.
    const now = Date.now();
    if (!update.installing && announced?.version !== update.version) {
      announced = { version: update.version, at: now };
      setTimeout(() => render(), ANNOUNCE_MS + 50);
    }
    announcing = !update.installing && announced !== null && now - announced.at < ANNOUNCE_MS;
    install = el("span", "update-slot", button);
    if (announcing && announced) {
      const capsule = el(
        "button",
        `update-announce${now - announced.at < 300 ? " enter" : ""}`,
        el("span", "announce-lines", el("span", "", `LIMITA ${update.version} IS OUT`), el("span", "muted", "CLICK TO UPDATE")),
        el("span", "announce-glyph", glyph()),
      );
      // The icon underneath is already an accessible tab stop for this action.
      capsule.tabIndex = -1;
      (capsule as HTMLButtonElement).disabled = update.checking;
      capsule.addEventListener("click", () => invoke("install_update"));
      install.append(capsule);
    }
  }

  const glyph = el("span", "app-glyph");
  // Titles left, buttons right; the prime-time badge, when shown, in the middle of the panel.
  // Where the spelled-out update button would reach it, it steps aside (see `hideCoveredBadge`).
  const badge = current.primeTime ? primeTimeBadge(current.primeTime) : el("div");
  const header = el(
    "header",
    "",
    el("div", "header-side", glyph, el("div", "titles", el("div", "name-row", el("span", "app-name", "LIMITA"), version && el("span", "version", `v${version}`)), el("div", "caption", "AI USAGE MONITOR"))),
    badge,
    el("div", "header-side end", install, hover, pin, snow, settings, current.services.length > 0 && refresh),
  );

  const all = current.services;
  const visible = visibleProviderCount(all.length);
  const paging = visible < all.length;
  const start = Math.max(0, all.findIndex(({ id }) => id === firstProvider));
  const offset = slide?.step === -1 ? -1 : 0;
  const services = paging
    ? Array.from({ length: visible + (slide ? 1 : 0) }, (_, index) =>
      all[(start + offset + index + all.length) % all.length])
    : all;

  const body = all.length === 0
    ? connectPrompt(current)
    : el("div", "columns", ...services.flatMap((service, index) => [
      index > 0 ? el("div", "divider vertical") : null,
      column(service),
    ]));

  const dashboard = el("div", "dashboard", header, el("div", "divider horizontal"));
  dashboard.style.maxHeight = `${Math.max(1, (workHeight ?? screen.availHeight) - 24 - snowRoom())}px`;
  dashboard.style.maxWidth = `${availableWidth()}px`;
  const scroll = el("div", "dashboard-scroll");
  dashboard.append(scroll);
  if (meterError) {
    const dismiss = actionButton("dismiss-error", "Dismiss error", "ok", document.createTextNode("OK"), () => {
      meterError = null;
      render();
    });
    const alert = el("div", "error panel-error", icon("warning"), el("span", "", meterError), dismiss);
    alert.setAttribute("role", "alert");
    scroll.append(alert);
  }
  const content = el("div", "provider-content");
  const appendTrack = (row: HTMLElement) => {
    const track = el("div", "provider-track", row);
    content.append(paging ? el("div", "provider-viewport", track) : track);
  };
  appendTrack(body);
  if (services.some((service) => service.foldedMeters.length)) {
    // Capsules stay aligned with the provider even during a slide. A provider with
    // nothing folded still occupies a column.
    appendTrack(el("div", "columns folded-row", ...services.flatMap((service, index) => [
      index > 0 ? el("div", "divider vertical") : null,
      el("div", "column folded", ...service.foldedMeters.map((name) => foldButton(service, name))),
    ])));
  }
  const canShowActivity = all.some(({ id }) => reportsSpending(id) || !providerUsesSettings(id));
  if (canShowActivity) {
    const loading = activity.expanded && activity.loading ? el("span", "caption loading", "Reading logs…") : null;
    loading?.setAttribute("role", "status");
    content.append(el("div", "activity-toggle-row", activity.expanded && periodSwitch(), loading, activityToggle()));
  }
  if (canShowActivity && activity.expanded && activity.grids.length > 0) {
    const columns = services.map(activityChart);
    const alignControls = columns.some(({ control }) => control);
    const graphRow = el("div", "columns", ...columns.flatMap(({ chart, control }, index) => {
      chart.querySelector(".activity-controls")?.remove();
      if (alignControls) chart.prepend(el("div", "activity-controls", control));
      return [index > 0 ? el("div", "divider vertical") : null, chart];
    }));
    content.append(el("div", "divider horizontal"));
    appendTrack(graphRow);
  }

  if (paging) {
    const strip = el("div", "provider-strip", providerNavigation(-1), content, providerNavigation(1));
    strip.style.setProperty("--navigation-width", `${navigationWidth}px`);
    strip.style.setProperty("--visible-cards", String(visible));
    strip.style.setProperty("--track-cards", String(services.length));
    scroll.append(strip);
  } else {
    scroll.append(content);
  }
  if (visible > 0) {
    const minimum = visible * (columnWidth + 1) + 1 + (paging ? 2 * navigationWidth : 0);
    dashboard.style.width = `${Math.min(availableWidth(), minimum)}px`;
  }
  return dashboard;
}

// MARK: - Activity

const PERIODS: { id: Period; title: string }[] = [
  { id: "week", title: "WEEK" },
  { id: "month", title: "MONTH" },
  { id: "all", title: "ALL" },
];

// Keep hundreds of calendar cells and their listeners intact across countdown
// ticks and provider slides. A fresh grid from Rust invalidates its chart.
const charts = new WeakMap<ActivityGrid, { mode: ChartMode; modes: ChartMode[]; chart: HTMLElement }>();

function activityChart({ id, name }: ServiceView) {
  const spending = activity.spending.find((entry) => entry.grid.id === id);
  const grid = spending?.grid ?? activity.grids.find((entry) => entry.id === id);
  if (!grid || (providerUsesSettings(id) && !spending) || (activity.loading && grid.message && !spending)) {
    return { chart: el("section", `column activity ${id}`), control: null };
  }
  const cached = charts.get(grid);
  const modes = cached?.modes ?? availableModes(spending);
  const chosen = chartModes.get(id);
  // The user's choice while the history supports it, otherwise tokens before money.
  const mode = chosen && modes.includes(chosen) ? chosen : modes.includes("tokens") ? "tokens" : "money";
  const chart = cached?.mode === mode ? cached.chart
    : spending ? spendingColumn(spending, mode) : activityColumn(grid);
  charts.set(grid, { mode, modes, chart });
  return { chart, control: modes.length > 1 ? chartModeSwitch(id, name, modes, mode) : null };
}

/** The graphs a provider's history can fill. */
function availableModes(spending?: SpendingGrid): ChartMode[] {
  const modes: ChartMode[] = [];
  if (spending?.tokenGrid) modes.push("tokens");
  if (Object.values(spending?.history?.days ?? {}).some((models) => Object.keys(models).some(Boolean))) modes.push("models");
  modes.push("money");
  return modes;
}

type ActivityCommand = "activity" | "activity_for_weeks" | "set_activity_expanded" | "set_activity_period";
let activityQueue = Promise.resolve();
let activityRequest = 0;

/** Serialize the two preference writes, and publish only the newest response.
 * The scan itself runs in the background. Resizes and data notifications only
 * ask Rust for a projection of the cache. */
function requestActivity(command: ActivityCommand, args: { expanded?: boolean; period?: Period; weeks?: number | null; force?: boolean } = {}) {
  if (mode !== "dashboard") return;
  const request = ++activityRequest;
  const presentation = revision;
  activityPending = true;
  clearTimeout(resizeTimer);
  activityQueue = activityQueue.then(async () => {
    if (mode !== "dashboard" || revision !== presentation) return;
    if (command === "activity_for_weeks" && request !== activityRequest) return;
    const data = await invoke<ActivityPanel>(command, args);
    if (mode !== "dashboard" || revision !== presentation || request !== activityRequest) return;
    activityPending = false;
    shownWeeks = data.expanded && data.period === "all" ? args.weeks ?? 0 : 0;
    activity = data;
    render();
  }).catch((error) => {
    console.error("Could not load activity", error);
    if (request === activityRequest && mode === "dashboard" && revision === presentation) {
      activityPending = false;
      activity = { ...activity, loading: false };
      if (command !== "activity_for_weeks") render();
    }
  });
}

/** WEEK · MONTH · ALL, shared by every service's graph. */
function periodSwitch(): HTMLElement {
  const controls = el("div", "period-switch", ...PERIODS.map(({ id, title }) => {
    const button = el("button", id === activity.period ? "selected" : "", title);
    button.id = `period-${id}`;
    button.setAttribute("aria-pressed", String(id === activity.period));
    button.addEventListener("click", () => {
      if (id === activity.period) return;
      hovered = null;
      requestActivity("set_activity_period", { period: id });
    });
    return button;
  }));
  controls.setAttribute("role", "group");
  controls.setAttribute("aria-label", "Period");
  return controls;
}

function chartModeSwitch(service: ServiceView["id"], name: string, modes: ChartMode[], selected: ChartMode): HTMLElement {
  const controls = el("div", "period-switch chart-mode-switch");
  controls.dataset.service = service;
  controls.setAttribute("role", "group");
  controls.setAttribute("aria-label", `${name} graph`);
  for (const id of modes) {
    const button = el("button", id === selected ? "selected" : "", id.toUpperCase());
    button.id = `chart-${service}-${id}`;
    button.setAttribute("aria-pressed", String(id === selected));
    button.addEventListener("click", () => {
      if (id === selected) return;
      chartModes.set(service, id);
      render();
      app.querySelector<HTMLElement>(`.chart-mode-switch[data-service="${service}"] .selected`)?.focus();
    });
    controls.append(button);
  }
  return controls;
}

function spendingColumn(entry: SpendingGrid, mode: ChartMode): HTMLElement {
  const { history } = entry;
  const inTokens = mode === "tokens" && entry.tokenGrid !== null;
  const grid = inTokens ? entry.tokenGrid! : entry.grid;
  if (!history || Object.keys(history.days).length === 0) {
    return el("section", `column activity spending ${grid.id}`, el("p", "activity-message", "No spending history yet"));
  }
  const days = inTokens ? history.tokens ?? {} : history.days;
  const money = new Intl.NumberFormat(undefined, { style: "currency", currency: history.currency, maximumFractionDigits: 6 });
  const count = new Intl.NumberFormat("en-US", { maximumFractionDigits: 0 });
  const breakdown = (day: ActivityDay) => Object.entries(days[day.key] ?? {})
    .filter(([name]) => name)
    .sort((a, b) => b[1] - a[1])
    .map(([name, amount]) => `${name} ${(inTokens ? count : money).format(amount)}`)
    .join(" · ");
  const bestEffort = history.estimated ? el("div", "caption", "Estimated from balance changes") : null;
  if (grid.layout !== "row") {
    const node = activityColumn(grid, mode === "money" ? undefined : breakdown);
    if (bestEffort) node.append(bestEffort);
    return node;
  }

  const node = el("section", `column activity spending ${grid.id}`);
  const total = (amounts: Record<string, number> = {}) => Object.values(amounts).reduce((sum, amount) => sum + amount, 0);
  const positive = (amounts: Record<string, number> = {}) => Math.max(0, total(amounts));
  const peak = Math.max(0.000001, ...grid.cells[0].map((day) => {
    const amounts = day ? days[day.key] : undefined;
    return mode === "models"
      ? Object.values(amounts ?? {}).reduce((sum, amount) => sum + Math.max(0, amount), 0)
      : positive(amounts);
  }));
  const details = el("div", "caption spend-detail");
  const palette = ["#64adf5", "#f69b5a", "#72d4b4", "#a8aeb8", "#e787ae", "#efcf67", "#68cadc"];
  const models = [...new Set(Object.keys(days).sort().flatMap((day) => Object.keys(days[day]).filter(Boolean).sort()))];
  const modelColors = new Map(models.map((model, index) => [model, palette[index % palette.length]]));
  const graph = el("div", "spend-bars");
  for (const [index, day] of grid.cells[0].entries()) {
    if (!day) continue;
    const amounts = days[day.key];
    const grouped = mode === "money" ? "" : breakdown(day);
    const caption = [day.label, day.chip, grouped].filter(Boolean).join(" · ");
    const button = el("button", "spend-bar");
    button.id = `spend-${grid.id}-${day.key}`;
    button.setAttribute("aria-label", caption);
    button.title = caption;
    const show = () => { details.textContent = details.title = caption; };
    const hide = () => { if (document.activeElement !== button) details.textContent = ""; };
    button.addEventListener("pointerenter", show);
    button.addEventListener("pointerleave", hide);
    button.addEventListener("focus", show);
    button.addEventListener("blur", () => { details.textContent = ""; });
    const track = el("span", "spend-stack");
    if (amounts) {
      const groups = mode === "models" ? Object.entries(amounts).filter(([name]) => name).sort(([a], [b]) => a.localeCompare(b)) : [];
      const parts: [string, number][] = groups.length ? groups : [["", positive(amounts)]];
      for (const [name, cost] of parts) {
        if (cost <= 0 && parts.length > 1) continue;
        const segment = el("span", "spend-segment");
        segment.style.height = `${Math.max(1, 96 * Math.max(0, cost) / peak)}px`;
        segment.style.background = modelColors.get(name) ?? palette[0];
        track.append(segment);
      }
    }
    button.append(track);
    const label = index % 3 === 0
      ? new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric", timeZone: "UTC" }).format(new Date(day.key))
      : " ";
    graph.append(el("div", "spend-day", button, el("span", "caption", label)));
  }
  node.append(activitySummary(grid.summary), graph, details);
  if (bestEffort) node.append(bestEffort);
  return node;
}

/** Opens and closes the graphs below the dashboard controls. */
function activityToggle(): HTMLElement {
  const button = el("button", `activity-toggle${activity.expanded ? " open" : ""}`, el("span", "", "ACTIVITY"), icon("chevron"));
  button.id = "activity";
  button.setAttribute("aria-expanded", String(activity.expanded));
  button.setAttribute("aria-label", activity.expanded ? "Hide activity" : "Show activity");
  button.addEventListener("click", () => {
    const expanded = !activity.expanded;
    hovered = null;
    activity = { ...activity, expanded, loading: expanded, grids: [], spending: [] };
    render();
    requestActivity("set_activity_expanded", { expanded });
  });
  return button;
}

function activitySummary(items: ActivityGrid["summary"]): HTMLElement {
  return el("div", "activity-summary", ...items.map(({ label, value }) =>
    el("div", "tile", el("div", "caption nowrap", label), el("div", "tile-value digits", value))));
}

/** One service: the summary tiles, the graph, and under it the hovered day and the
 * legend. Cells fill the column; nothing scrolls or is cut off. Hovering a day shows its
 * value in a chip over it. */
function activityColumn(grid: ActivityGrid, dayDetails?: (day: ActivityDay) => string): HTMLElement {
  const node = el("section", `column activity ${grid.id}`);
  if (grid.message) {
    node.append(el("p", "activity-message", grid.message));
    return node;
  }
  const chip = el("span", "activity-chip");
  const date = el("div", "caption nowrap activity-date");
  const details = dayDetails ? el("div", "caption activity-breakdown") : null;
  const columns = grid.cells[0]?.length ?? 0;
  const labelled = grid.rowLabels.some((label) => label !== null);

  const graph = el("div", `activity-graph ${grid.layout}`);
  graph.style.gridTemplateColumns = `${labelled ? "26px " : ""}repeat(${columns}, ${grid.layout === "weeks" ? "19px" : "minmax(0, 1fr)"})`;

  const show = (day: ActivityDay | null, cell: HTMLElement | null) => {
    graph.querySelector(".cell.hovered")?.classList.remove("hovered");
    hovered = day && { service: grid.id, day };
    date.textContent = day ? day.label : "";
    graph.setAttribute("aria-label", day ? `Daily calendar, ${day.label}, ${day.chip}` : "Daily calendar");
    if (details && dayDetails) details.textContent = details.title = day ? dayDetails(day) : "";
    if (!day || !cell) {
      chip.style.display = "none";
      return;
    }
    cell.classList.add("hovered");
    chip.textContent = day.chip;
    chip.style.display = "block";
    // Centred over the cell, kept inside the column.
    const box = node.getBoundingClientRect();
    const rect = cell.getBoundingClientRect();
    const width = chip.getBoundingClientRect().width;
    const left = Math.min(Math.max(rect.left + rect.width / 2 - box.left - width / 2, 0), box.width - width);
    chip.style.left = `${left}px`;
    chip.style.top = `${rect.top - box.top - 19}px`;
  };

  const newest = grid.cells.flat().reduce<ActivityDay | null>((current, day) =>
    day && (!current || day.key > current.key) ? day : current, null);
  const showDay = (day: ActivityDay) => show(day, graph.querySelector<HTMLElement>(`[data-key="${day.key}"]`));
  graph.tabIndex = 0;
  graph.id = `calendar-${grid.id}`;
  graph.setAttribute("role", "group");
  graph.setAttribute("aria-label", "Daily calendar");
  graph.addEventListener("focus", () => { if (newest && hovered?.service !== grid.id) showDay(newest); });
  graph.addEventListener("blur", () => show(null, null));
  graph.addEventListener("keydown", (event) => {
    const directions: Record<string, [number, number]> = { ArrowLeft: [0, -1], ArrowRight: [0, 1], ArrowUp: [-1, 0], ArrowDown: [1, 0] };
    const direction = directions[event.key];
    if (!direction) return;
    event.preventDefault();
    const selected = hovered?.service === grid.id ? hovered.day : null;
    if (!selected) { if (newest) showDay(newest); return; }
    const row = grid.cells.findIndex((cells) => cells.some((day) => day?.key === selected.key));
    const column = grid.cells[row]?.findIndex((day) => day?.key === selected.key) ?? -1;
    const day = grid.cells[row + direction[0]]?.[column + direction[1]];
    if (row >= 0 && column >= 0 && day) showDay(day);
  });

  // Labels over the columns, then one grid row per row of days.
  if (labelled) graph.append(el("span"));
  for (const label of grid.columnLabels) graph.append(el("span", `column-label ${grid.layout}`, label ?? ""));
  grid.cells.forEach((row, index) => {
    if (labelled) graph.append(el("span", "row-label", grid.rowLabels[index] ?? ""));
    for (const day of row) {
      const cell = el("span", day ? `cell l${day.level}` : "cell empty");
      if (day) {
        cell.dataset.key = day.key;
        cell.addEventListener("mouseenter", () => show(day, cell));
        cell.addEventListener("click", () => show(day, cell));
      }
      graph.append(cell);
    }
  });
  graph.addEventListener("mouseleave", () => {
    if (document.activeElement !== graph) show(null, null);
  });
  // Puts the chip back over the hovered day once the column is laid out (see `render`).
  node.addEventListener("restore", () => {
    if (hovered?.service !== grid.id) return;
    const cell = graph.querySelector<HTMLElement>(`[data-key="${hovered.day.key}"]`);
    const currentDay = grid.cells.flat().find((day) => day?.key === hovered?.day.key);
    show(cell ? currentDay ?? null : null, cell);
  });

  const legend = el("div", "activity-legend", el("span", "", "LESS"), ...[0, 1, 2, 3, 4].map((l) => el("span", `cell l${l}`)), el("span", "", "MORE"));
  node.append(activitySummary(grid.summary), graph, el("div", "activity-footer", date, legend), chip);
  if (details) node.append(details);
  return node;
}

/** The spelled-out update button grows left over the header from the ⤓ button; the badge
 *  in the middle hides while the two would touch, whatever the number of columns. Measured
 *  without transforms, so the capsule's grow-in animation does not hide an overlap. */
function hideCoveredBadge() {
  const capsule = app.querySelector<HTMLElement>(".update-announce");
  const slot = app.querySelector<HTMLElement>(".update-slot");
  const badge = app.querySelector<HTMLElement>(".prime-time");
  if (!capsule || !slot || !badge) return;
  // `right: -4px` in styles.css: the capsule's round end sits 4 px right of the button.
  const capsuleLeft = slot.getBoundingClientRect().right + 4 - capsule.offsetWidth;
  if (capsuleLeft < badge.getBoundingClientRect().right + 9) badge.classList.add("covered");
}

/** Puts each hover chip back over its day. Runs after the dashboard is in the document. */
function restoreActivity() {
  for (const node of Array.from(app.querySelectorAll(".column.activity"))) node.dispatchEvent(new Event("restore"));
}

/** One pass through the sprite sheet: 196 frames at 24 fps, as in `.burning-gauge`. */
const GAUGE_LOOP_MS = (196 / 24) * 1000;

/** Says that a service is in its peak hours, when work burns through its limits faster. */
function primeTimeBadge(notice: PrimeTimeNotice): HTMLElement {
  const gauge = el("span", "burning-gauge");
  // Every view update rebuilds the header; resuming mid-loop keeps the animation smooth.
  gauge.style.animationDelay = `-${Math.round(performance.now() % GAUGE_LOOP_MS)}ms`;
  const node = el(
    "div",
    "prime-time",
    gauge,
    el(
      "div",
      "prime-lines",
      el("div", "", notice.strong && el("strong", "", notice.strong), notice.title),
      el("div", "", notice.detail),
    ),
  );
  node.setAttribute("aria-label", `${notice.strong ?? ""}${notice.title} ${notice.detail}`);
  return node;
}

function connectPrompt(current: PanelView): HTMLElement {
  const more = el("button", "caption", "More providers");
  more.id = "more-providers";
  more.addEventListener("click", () => invoke("open_settings", { tab: "providers" }));
  return el(
    "div",
    "connect",
    el("p", "value muted", "Connect a service to see its limits."),
    ...current.connect.slice(0, 3).map((option) => {
      const button = el("button", "connect-button", badge(option.id, "small"), el("span", "", option.label), el("span", "spacer"), icon("plus", "muted"));
      button.id = `connect-${option.id}`;
      // A key is needed first, and it is entered in Settings.
      button.addEventListener("click", () =>
        option.inSettings ? invoke("open_settings", { tab: "providers" }) : invoke("connect", { service: option.id }),
      );
      return button;
    }),
    more,
  );
}

function providerMenu(service: ServiceView): HTMLElement {
  const menu = el("details", "provider-menu");
  menu.id = `menu-${service.id}`;
  const summary = el("summary", "round", "⋯");
  summary.id = `options-${service.id}`;
  summary.title = `Options for ${service.name}`;
  summary.setAttribute("aria-label", summary.title);
  const disconnect = el("button", "provider-disconnect", "Disconnect");
  disconnect.id = `disconnect-${service.id}`;
  disconnect.setAttribute("aria-label", `Disconnect ${service.name}`);
  const error = el("p", "activity-message");
  disconnect.addEventListener("click", async () => {
    try {
      await invoke("disconnect", { service: service.id });
      menu.removeAttribute("open");
    } catch (failure) {
      error.textContent = String(failure);
    }
  });
  menu.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && menu.hasAttribute("open")) {
      event.stopPropagation();
      menu.removeAttribute("open");
      summary.focus();
    }
  });
  menu.append(summary, el("div", "provider-menu-items", disconnect, error));
  return menu;
}

function balanceHeadline(balance: NonNullable<ServiceView["balanceHeadline"]>, stale: boolean): HTMLElement {
  const bar = balance.fraction === null ? null : el("div", "bar", el("span", "fill accentSoft"));
  if (bar?.firstElementChild instanceof HTMLElement) {
    bar.firstElementChild.style.width = `${balance.fraction! * 100}%`;
  }
  const track = bar || balance.caption ? el("div", "meter-track",
    bar && el("div", "bar-line", bar, balance.amount && el("div", "caption meter-caption nowrap", balance.amount)),
    balance.caption && el("div", "caption meter-caption nowrap", balance.caption)) : null;
  return el("div", stale ? "meter stale" : "meter",
    el("div", "caption meter-caption nowrap", balance.title),
    el("div", "meter-body", el("span", "big digits", balance.value), track));
}

function column(service: ServiceView): HTMLElement {
  // Name on the left, how fresh the data is on the right. The meter titles already
  // say "used" or "left".
  const head = el(
    "div",
    "column-head",
    badge(service.id),
    el("div", "service-name", el("span", "service-name-label", service.name), dot(service.level, service.stale)),
    el("span", "spacer"),
    el("div", "head-status",
      el("div", "head-status-line", el("div", "caption", service.status), providerMenu(service)),
      service.updated ? el("div", "caption faint", service.updated) : null),
  );

  const node = el("section", `column ${service.id}`, head);
  node.setAttribute("aria-label", service.name);
  if (service.setupMessage) {
    const ok = el("button", "ok", "OK");
    ok.id = `dismiss-${service.id}`;
    ok.addEventListener("click", () => invoke("dismiss_setup"));
    node.append(el("div", "setup", el("p", "value", service.setupMessage), ok));
    return node;
  }
  if (!service.updated && service.meters.length === 0) {
    node.append(el("p", "value muted", service.message ?? "No data"));
    return node;
  }
  // One row per meter: the limits, then the credits.
  if (service.balanceHeadline) node.append(balanceHeadline(service.balanceHeadline, service.stale));
  const meters = [...service.meters, ...service.credits];
  if (meters.length) node.append(el("div", "meters", ...meters.map((m, index) => meter(m, service, index))));
  // Tiles two to a row, on the meters' grid.
  if (service.details.length > 0) {
    node.append(
      el("div", "details", ...service.details.map((row) => el("div", "tile", el("div", "caption", row.label), el("div", "tile-value digits", row.value)))),
    );
  }
  if (service.reset) node.append(resetLine(service.id, service.reset));
  if (service.error) node.append(el("div", "error", icon("warning"), el("span", "", service.error)));
  return node;
}

/** The newest limit reset, e.g. "RESET FOR EVERYONE · 5 HOURS AGO", with the tracker's
 *  credit under it. The title opens the announcement, the credit the tracker; Rust
 *  picks both links (`open_reset`). */
function resetLine(service: ServiceView["id"], line: NonNullable<ServiceView["reset"]>): HTMLElement {
  const title = el(line.hasLink ? "button" : "div", "reset-title", icon("reset"), el("span", "caption", line.title));
  title.id = `reset-${service}`;
  if (line.hasLink) title.addEventListener("click", () => invoke("open_reset", { service, site: false }));
  const node = el("div", "reset-line", title);
  if (line.credit) {
    const credit = el("button", "caption faint reset-credit", line.credit);
    credit.id = `credit-${service}`;
    credit.addEventListener("click", () => invoke("open_reset", { service, site: true }));
    node.append(credit);
  }
  return node;
}

function foldButton(service: ServiceView, name: string, row?: { title: string; index: number }): HTMLElement {
  // Several rows can share a fold key while displaying different window titles.
  const label = row?.title ?? name;
  const title = `${row ? "Collapse" : "Show"} ${label} for ${service.name}`;
  const button = actionButton(`meter-${service.id}-${encodeURIComponent(name)}-${row?.index ?? 0}`, title,
    row ? "fold-meter" : "folded-meter", el("span", "", label),
    async () => {
      const request = revision;
      meterError = null;
      try {
        await invoke("set_meter_collapsed", { service: service.id, name, collapsed: !!row });
      } catch (error) {
        if (mode !== "dashboard" || revision !== request) return;
        meterError = String(error);
        render();
        app.querySelector(".dashboard-scroll")?.scrollTo(0, 0);
      }
    });
  button.dataset.fold = `${service.id}.${name}`;
  button.setAttribute("aria-expanded", String(!!row));
  button.append(icon("chevron"));
  return button;
}

/** The title on top; under it the value, then the bar (with the dollars right of it, for
 *  credits) over the countdown. */
function meter(m: Meter, service: ServiceView, index: number): HTMLElement {
  const fill = el("span", `fill ${m.tone}`);
  fill.style.width = `${Math.round(m.fill * 1000) / 10}%`;
  const highlight = m.highlight ? el("span", "fill share highlight") : null;
  if (highlight) highlight.style.width = `${Math.round((m.highlight ?? 0) * 1000) / 10}%`;
  const amount = m.amount ? el("span", "caption meter-caption digits nowrap amount", m.amount) : null;
  return el(
    "div",
    `meter${service.stale && m.tone !== "unlimited" ? " stale" : ""}${m.tone === "unlimited" ? " unlimited" : ""}`,
    el("div", "caption meter-caption meter-heading",
      m.foldKey ? foldButton(service, m.foldKey, { title: m.title, index }) : m.title),
    el(
      "div",
      "meter-body",
      m.tone === "unlimited" ? icon("infinity", "big") : el("span", "big digits", m.value),
      el("div", "meter-track", el("div", "bar-line", el("div", "bar", fill, highlight), amount), el("div", "caption meter-caption nowrap", m.caption)),
    ),
  );
}

// MARK: - Rendering and sizing

function render(modeChanged = false, startingSlide = false) {
  if (!view || mode === "hidden" || revision !== latestRevision || (slide && !startingSlide)) return;
  const active = document.activeElement as HTMLElement | null;
  const focused = active?.id;
  const fold = active?.dataset.fold;
  // Moving a cached calendar out of the old tree dispatches blur, which clears
  // the hovered cell. Restore it after layout before returning keyboard focus.
  const selectedDay = hovered;
  const openMenu = app.querySelector("details[open]")?.id;
  const scroll = app.querySelector(".dashboard-scroll")?.scrollTop ?? 0;
  reconcileProviders(view.services);
  const content = mode === "pill" ? pill(view) : dashboard(view);
  app.replaceChildren(content);
  app.classList.toggle("snow-room", snowRoom() > 0);
  if (mode === "pill") fitPill(content, view.pill.length);
  if (mode === "dashboard") {
    const header = content.querySelector("header")!;
    header.style.width = "max-content";
    const headerWidth = header.offsetWidth + 2;
    header.style.removeProperty("width");
    if (headerWidth > availableWidth()) header.classList.add("compact");
    if (content.style.width) content.style.width = `${Math.max(parseFloat(content.style.width), headerWidth)}px`;
    if (openMenu) document.getElementById(openMenu)?.setAttribute("open", "");
    content.querySelector(".dashboard-scroll")!.scrollTop = scroll;
    hideCoveredBadge();
    hovered = selectedDay;
    restoreActivity();
    scheduleActivityWidth();
  }
  if (focused && active !== app) {
    const target = document.getElementById(focused);
    if (target) target.focus({ preventScroll: true });
    else if (fold) {
      Array.from(app.querySelectorAll<HTMLElement>("[data-fold]"))
        .find((button) => button.dataset.fold === fold)?.focus();
    }
  }
  const snowy = holiday.inSeason && holiday.enabled;
  if (snowy && mode === "dashboard") snowOn(content, reduceMotion.matches);
  else snowOff();
  if (snowy && mode === "pill") capPill(content);
  // Measure synchronously: when hidden the webview gets no animation frames,
  // and Rust waits for this size before making it visible.
  // Layout dimensions exclude the scale of the presentation animation. An
  // Activity result arriving mid-spring must not shrink the native window.
  const box = { width: content.offsetWidth, height: content.offsetHeight + snowRoom() };
  const size = `${revision}:${Math.ceil(box.width)}x${Math.ceil(box.height)}`;
  if (!modeChanged && size === reported) return;
  reported = size;
  invoke("panel_resized", { width: box.width, height: box.height, revision });
}

function visibleWeeks() {
  if (activity.period !== "all" || !activity.expanded) return null;
  const graph = app.querySelector<HTMLElement>(".activity-graph.weeks");
  return graph ? Math.max(1, Math.min(520, Math.floor((graph.clientWidth - 26) / 22))) : null;
}

function scheduleActivityWidth() {
  clearTimeout(resizeTimer);
  if (mode !== "dashboard" || !activity.expanded || activity.period !== "all" || activityPending || slide) return;
  resizeTimer = setTimeout(() => {
    const weeks = visibleWeeks();
    if (weeks && weeks !== shownWeeks) requestActivity("activity_for_weeks", { weeks });
  }, 100);
}
window.addEventListener("resize", scheduleActivityWidth);

/** Both meters share the width of the longest countdown, so it always fits on one line. */
function sizeMeters(longest: string) {
  const probe = el("span", "caption meter-caption probe", longest);
  document.body.append(probe);
  const meterWidth = Math.ceil(probe.getBoundingClientRect().width) + 4;
  columnWidth = 2 * meterWidth + 46;
  document.documentElement.style.setProperty("--meter", `${meterWidth}px`);
  probe.remove();
}

let latestRevision = -1;
let viewSequence = 0;
let transition: Animation | undefined;
let hideTimer: ReturnType<typeof setTimeout> | undefined;

function cancelTransition() {
  clearTimeout(hideTimer);
  transition?.cancel();
  transition = undefined;
}

function hide(nextRevision: number) {
  latestRevision = revision = nextRevision;
  mode = "hidden";
  ++activityRequest;
  activityPending = false;
  meterError = null;
  clearTimeout(resizeTimer);
  cancelTransition();
  stopSlide();
  app.inert = true;
  const finish = () => {
    if (revision !== nextRevision || mode !== "hidden") return;
    snowOff();
    app.replaceChildren();
    hovered = null;
    // Drop cached graph nodes and their listeners while the panel is hidden.
    activity = { ...activity, loading: false, grids: [], spending: [] };
    shownWeeks = 0;
    invoke("panel_hidden", { revision: nextRevision });
  };
  if (!app.firstElementChild || reduceMotion.matches) {
    finish();
    return;
  }
  transition = app.animate([{ opacity: 1 }, { opacity: 0, transform: "translateY(-5px)" }],
    { duration: 150, easing: "ease-in", fill: "forwards" });
  hideTimer = setTimeout(finish, 150);
}

function replaceView(next: PanelView) {
  const oldOrder = view?.services.map(({ id }) => id).join(",");
  view = next;
  const changed = oldOrder !== view.services.map(({ id }) => id).join(",");
  if (changed) {
    stopSlide();
    for (const id of chartModes.keys()) {
      if (!view.services.some((service) => service.id === id)) chartModes.delete(id);
    }
  }
  return changed;
}

/** The backend stops sending view ticks to the hidden panel. Subscribe first,
 * then fetch a fresh snapshot on each presentation. A later mode always wins,
 * even if its IPC response finishes first. */
async function syncPresentation() {
  const before = viewSequence;
  const current = await invoke<Current>("current");
  if (current.revision < latestRevision || current.revision <= revision) return;
  if (current.mode === "hidden") {
    hide(current.revision);
    return;
  }
  const changingMode = mode !== current.mode;
  cancelTransition();
  stopSlide();
  latestRevision = revision = current.revision;
  mode = current.mode;
  workWidth = current.workWidth;
  workHeight = current.workHeight;
  version = current.version;
  hoverPill = current.hoverPill;
  floating = current.floating;
  holiday = current.holiday;
  update = current.update;
  providersAtOnce = current.providersAtOnce;
  if (!view || before === viewSequence) replaceView(current.view);
  if (!columnWidth) sizeMeters(current.view.longestResetText);
  app.inert = false;
  render(true);
  if (changingMode && !reduceMotion.matches) {
    transition = app.animate([
      { opacity: 0, transform: "translateY(-5px) scale(.958)", easing: "cubic-bezier(.15,.7,.25,1)" },
      { opacity: 1, transform: "translateY(0) scale(1)", offset: .62, easing: "ease-in-out" },
      { opacity: 1, transform: "scale(.997)", offset: .8, easing: "ease-out" },
      { opacity: 1, transform: "scale(1)" },
    ], { duration: 280 });
  }
  if (mode === "dashboard") {
    if (current.takesFocus && !app.contains(document.activeElement)) app.focus({ preventScroll: true });
    if (changingMode || activityPending) requestActivity("activity");
    else if (activity.expanded) requestActivity("activity_for_weeks", { weeks: visibleWeeks() });
  }
}

function closeMenus(except?: EventTarget | null) {
  const open = app.querySelector("details[open]");
  if (!open || (except instanceof Node && open.contains(except))) return false;
  open.removeAttribute("open");
  if (!except) open.querySelector("summary")?.focus();
  return true;
}

function onKeyDown(event: KeyboardEvent) {
  if (mode !== "dashboard" || event.defaultPrevented || event.isComposing || event.metaKey) return;
  const target = event.target as HTMLElement;
  if (event.key === "Escape") {
    if (!closeMenus()) invoke("hide_panel");
  } else if (event.ctrlKey && !event.shiftKey && !event.altKey && event.code === "KeyR") {
    if (!event.repeat) refreshDashboard();
  } else if (event.ctrlKey && !event.shiftKey && !event.altKey && event.code === "Comma") {
    if (!event.repeat) invoke("open_settings");
  } else if (event.ctrlKey && event.altKey && !event.shiftKey && event.code === "KeyC" && floating) {
    if (!event.repeat) invoke("center_floating");
  } else if (event.ctrlKey || event.shiftKey || event.altKey) {
    return;
  } else if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
    const step = event.key === "ArrowRight" ? 1 : -1;
    const group = target.closest(".period-switch, .spend-bars");
    if (group) {
      const buttons = Array.from(group.querySelectorAll("button"));
      const next = buttons[(buttons.indexOf(target as HTMLButtonElement) + step + buttons.length) % buttons.length];
      next.focus();
      if (group.classList.contains("period-switch")) next.click();
    } else {
      closeMenus();
      pageProviders(step);
    }
  } else if (event.key === "ArrowDown" && target.matches("summary")) {
    target.parentElement?.setAttribute("open", "");
    target.parentElement?.querySelector("button")?.focus();
  } else if (event.key === "ArrowUp" && target.matches(".provider-disconnect")) {
    closeMenus();
  } else if (event.key === "ArrowUp" || event.key === "ArrowDown") {
    app.querySelector(".dashboard-scroll")?.scrollBy(0, event.key === "ArrowUp" ? -48 : 48);
  } else {
    // Keep Tab, Enter and Space native for buttons, menus and links.
    return;
  }
  event.preventDefault();
}

async function start() {
  app.tabIndex = -1;
  let ready = false;
  await Promise.all([
    document.fonts.load('10px "JetBrains Mono"').catch(() => undefined),
    listen<Presentation>("panel-mode", ({ payload }) => {
      if (!ready || payload.revision <= latestRevision) return;
      latestRevision = payload.revision;
      if (payload.mode === "hidden") hide(payload.revision);
      else syncPresentation();
    }),
    listen<PanelView>("view", ({ payload }) => {
      ++viewSequence;
      const changed = replaceView(payload);
      render();
      if (changed && activity.expanded && revision === latestRevision) requestActivity("activity");
    }),
    listen("activity-changed", () => {
      // The first scan may finish before the initial activity() reply arrives.
      if (activity.expanded || activityPending) requestActivity("activity_for_weeks", { weeks: visibleWeeks() });
    }),
    listen<{ enabled: boolean }>("hover-pill", ({ payload }) => {
      hoverPill = payload.enabled;
      render();
    }),
    listen<{ enabled: boolean }>("floating", ({ payload }) => {
      floating = payload.enabled;
      render();
    }),
    listen<Holiday>("holiday", ({ payload }) => {
      if (payload.inSeason === holiday.inSeason && payload.enabled === holiday.enabled) return;
      holiday = payload;
      render();
    }),
    listen<UpdateView>("update", ({ payload }) => {
      update = payload;
      render();
    }),
    listen<number | null>("providers-at-once", ({ payload }) => {
      stopSlide();
      providersAtOnce = payload;
      render();
    }),
  ]);
  app.addEventListener("pointerdown", (event) => closeMenus(event.target));
  app.addEventListener("focusin", (event) => closeMenus(event.target));
  app.addEventListener("mousedown", (event) => {
    if (!floating || mode !== "dashboard" || event.button !== 0) return;
    const target = event.target as HTMLElement;
    if (target.closest("button, a, input, summary, .provider-menu, .activity-graph")) return;
    if (target.matches(".dashboard-scroll") && event.offsetX >= target.clientWidth) return;
    invoke("start_drag");
  });
  reduceMotion.addEventListener("change", () => {
    stopSlide();
    if (mode === "hidden" && transition) hide(revision);
    else {
      cancelTransition();
      render();
    }
  });
  window.addEventListener("keydown", onKeyDown);
  await invoke("panel_ready");
  ready = true;
  await syncPresentation();
}

start();
