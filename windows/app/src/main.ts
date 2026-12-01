// Renders what Rust sends and reports the size it needs; Rust sizes and places the
// window (see `panel.rs`).

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { icons } from "./icons";
import { providerUsesSettings, reportsSpending } from "./view";
import type { SpendingGrid, ActivityDay, ActivityGrid, ActivityPanel, Meter, Mode, PanelView, Period, PrimeTimeNotice, ServiceView } from "./view";

let mode: Mode = "hidden";
let view: PanelView | null = null;
let hoverPill = true;
/** The dashboard floats where the user drags it (see `Panel::set_floating`). */
let floating = false;
/** A newer Limita, when GitHub has one (see `updater.rs`). */
let update: { version: string | null; installing: boolean; error: string | null } = { version: null, installing: false, error: null };
let version = "";
/** The update button is spelled out for `ANNOUNCE_MS` the first time the dashboard shows
 *  a version after launch. */
const ANNOUNCE_MS = 8000;
let announced: { version: string; at: number } | null = null;
let reported = "";
let activity: ActivityPanel = { expanded: false, period: "all", grids: [], spending: [] };
type ChartMode = "models" | "money";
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
let requestedWeeks = 0;
let resizeTimer: ReturnType<typeof setTimeout> | undefined;
/** The day under the cursor, kept across re-renders. */
let hovered: { service: ServiceView["id"]; day: ActivityDay } | null = null;

const app = document.getElementById("app")!;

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
  if (current.pill.length > 5) node.append(el("span", "", `+${current.pill.length - 5}`));
  return node;
}

// MARK: - Dashboard

function visibleProviderCount(connected: number): number {
  const available = (workWidth ?? screen.availWidth) - 24;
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

function dashboard(current: PanelView): HTMLElement {
  const refresh = el("button", "round", current.isRefreshing ? el("span", "spinner") : icon("refresh"));
  refresh.title = "Refresh";
  (refresh as HTMLButtonElement).disabled = current.isRefreshing;
  refresh.addEventListener("click", () => {
    invoke("refresh");
    loadActivity();
  });

  // No shortcut in the tooltips: shortcuts can be changed or turned off in Settings.
  const hover = el("button", `round${hoverPill ? "" : " crossed"}`, icon("cursor"));
  hover.title = hoverPill ? "Turn off the hover pill" : "Turn on the hover pill";
  hover.addEventListener("click", () => invoke("toggle_hover_pill"));

  const pin = el("button", `round${floating ? "" : " crossed"}`, icon("pin"));
  pin.title = floating ? "Unpin the floating window" : "Pin as a floating window";
  pin.addEventListener("click", () => invoke("toggle_floating"));

  const settings = el("button", "round", icon("gear"));
  settings.title = "Settings";
  settings.setAttribute("aria-label", "Settings");
  settings.addEventListener("click", () => invoke("open_settings"));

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
    (button as HTMLButtonElement).disabled = update.installing;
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
    el("div", "header-side end", install, hover, pin, settings, current.services.length > 0 && refresh),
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
  const content = el("div", "provider-content");
  const appendTrack = (row: HTMLElement) => {
    const track = el("div", "provider-track", row);
    content.append(paging ? el("div", "provider-viewport", track) : track);
  };
  appendTrack(body);
  const canShowActivity = all.some(({ id }) => reportsSpending(id) || !providerUsesSettings(id));
  if (canShowActivity) {
    content.append(el("div", "activity-toggle-row", activity.expanded && periodSwitch(), activityToggle()));
  }
  if (canShowActivity && activity.expanded && activity.grids.length > 0) {
    const columns = services.map(({ id, name }) => {
      const spending = activity.spending.find((entry) => entry.grid.id === id);
      const grid = activity.grids.find((entry) => entry.id === id);
      const supportsModels = Boolean(spending?.history
        && Object.values(spending.history.days).some((models) => Object.keys(models).some(Boolean)));
      const mode = supportsModels ? chartModes.get(id) ?? "money" : "money";
      const chart = reportsSpending(id) && spending
        ? spendingColumn(spending, mode)
        : grid && !providerUsesSettings(id) ? activityColumn(grid) : el("section", `column activity ${id}`);
      return { chart, control: supportsModels ? chartModeSwitch(id, name, mode) : null };
    });
    const alignControls = columns.some(({ control }) => control);
    const graphRow = el("div", "columns", ...columns.flatMap(({ chart, control }, index) => {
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
    dashboard.append(strip);
  } else {
    dashboard.append(content);
  }
  if (visible > 0) {
    const available = Math.max(1, (workWidth ?? screen.availWidth) - 24);
    const minimum = visible * (columnWidth + 1) + 1 + (paging ? 2 * navigationWidth : 0);
    dashboard.style.width = `${Math.min(available, minimum)}px`;
    dashboard.style.maxWidth = `${available}px`;
  }
  return dashboard;
}

// MARK: - Activity

const PERIODS: { id: Period; title: string }[] = [
  { id: "week", title: "WEEK" },
  { id: "month", title: "MONTH" },
  { id: "all", title: "ALL" },
];

async function loadActivity() {
  shownWeeks = 0;
  activity = await invoke<ActivityPanel>("activity");
  render();
}

/** WEEK · MONTH · ALL, shared by every service's graph. */
function periodSwitch(): HTMLElement {
  return el("div", "period-switch", ...PERIODS.map(({ id, title }) => {
    const button = el("button", id === activity.period ? "selected" : "", title);
    button.addEventListener("click", async () => {
      if (id === activity.period) return;
      hovered = null;
      shownWeeks = 0;
      requestedWeeks = 0;
      activity = await invoke<ActivityPanel>("set_activity_period", { period: id });
      render();
    });
    return button;
  }));
}

function chartModeSwitch(service: ServiceView["id"], name: string, selected: ChartMode): HTMLElement {
  const modes: ChartMode[] = ["models", "money"];
  const controls = el("div", "period-switch chart-mode-switch");
  controls.dataset.service = service;
  controls.setAttribute("role", "group");
  controls.setAttribute("aria-label", `${name} graph`);
  for (const id of modes) {
    const button = el("button", id === selected ? "selected" : "", id.toUpperCase());
    button.setAttribute("aria-pressed", String(id === selected));
    button.addEventListener("click", () => {
      if (id === selected) return;
      chartModes.set(service, id);
      shownWeeks = 0;
      requestedWeeks = 0;
      render();
      app.querySelector<HTMLElement>(`.chart-mode-switch[data-service="${service}"] .selected`)?.focus();
    });
    controls.append(button);
  }
  return controls;
}

function spendingColumn(entry: SpendingGrid, mode: ChartMode): HTMLElement {
  const { grid, history } = entry;
  if (!history || Object.keys(history.days).length === 0) {
    return el("section", `column activity spending ${grid.id}`, el("p", "activity-message", "No spending history yet"));
  }
  const { days } = history;
  const money = new Intl.NumberFormat(undefined, { style: "currency", currency: history.currency, maximumFractionDigits: 6 });
  const breakdown = (day: ActivityDay) => Object.entries(days[day.key] ?? {})
    .filter(([name]) => name)
    .sort((a, b) => b[1] - a[1])
    .map(([name, cost]) => `${name} ${money.format(cost)}`)
    .join(" · ");
  const bestEffort = history.estimated ? el("div", "caption", "Estimated from balance changes") : null;
  if (grid.layout !== "row") {
    const node = activityColumn(grid, mode === "models" ? breakdown : undefined);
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
    const grouped = mode === "models" ? breakdown(day) : "";
    const caption = [day.label, day.chip, grouped].filter(Boolean).join(" · ");
    const button = el("button", "spend-bar");
    button.setAttribute("aria-label", caption);
    const show = () => { details.textContent = caption; };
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
  button.setAttribute("aria-label", activity.expanded ? "Hide activity" : "Show activity");
  button.addEventListener("click", async () => {
    const expanded = !activity.expanded;
    if (!expanded) {
      activity = { ...activity, expanded, grids: [], spending: [] };
      render();
    }
    shownWeeks = 0;
    requestedWeeks = 0;
    activity = await invoke<ActivityPanel>("set_activity_expanded", { expanded });
    render();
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
    if (details && dayDetails) details.textContent = day ? dayDetails(day) : "";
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
  graph.addEventListener("mouseleave", () => show(null, null));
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
  more.addEventListener("click", () => invoke("open_settings", { tab: "providers" }));
  return el(
    "div",
    "connect",
    el("p", "value muted", "Connect a service to see its limits."),
    ...current.connect.slice(0, 3).map((option) => {
      const button = el("button", "connect-button", badge(option.id, "small"), el("span", "", option.label), el("span", "spacer"), icon("plus", "muted"));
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
  const summary = el("summary", "round", "⋯");
  summary.title = `Options for ${service.name}`;
  summary.setAttribute("aria-label", summary.title);
  const disconnect = el("button", "provider-disconnect", "Disconnect");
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
  if (service.setupMessage) {
    const ok = el("button", "ok", "OK");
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
  if (meters.length) node.append(el("div", "meters", ...meters.map((m) => meter(m, service.stale))));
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
  if (line.hasLink) title.addEventListener("click", () => invoke("open_reset", { service, site: false }));
  const node = el("div", "reset-line", title);
  if (line.credit) {
    const credit = el("button", "caption faint reset-credit", line.credit);
    credit.addEventListener("click", () => invoke("open_reset", { service, site: true }));
    node.append(credit);
  }
  return node;
}

/** The title on top; under it the value, then the bar (with the dollars right of it, for
 *  credits) over the countdown. */
function meter(m: Meter, stale: boolean): HTMLElement {
  const fill = el("span", `fill ${m.tone}`);
  fill.style.width = `${Math.round(m.fill * 1000) / 10}%`;
  const highlight = m.highlight ? el("span", "fill share highlight") : null;
  if (highlight) highlight.style.width = `${Math.round((m.highlight ?? 0) * 1000) / 10}%`;
  const amount = m.amount ? el("span", "caption meter-caption digits nowrap amount", m.amount) : null;
  return el(
    "div",
    `meter${stale ? " stale" : ""}${m.tone === "unlimited" ? " unlimited" : ""}`,
    el("div", "caption meter-caption nowrap", m.title),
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
  if (slide && !startingSlide) return;
  if (!view || mode === "hidden") {
    app.replaceChildren();
    hovered = null;
    reported = "";
    return;
  }
  const focused = document.activeElement?.id;
  reconcileProviders(view.services);
  app.replaceChildren(mode === "pill" ? pill(view) : dashboard(view));
  if (focused === "next-provider" || focused === "previous-provider") document.getElementById(focused)?.focus();
  if (mode === "dashboard") {
    const dashboard = app.querySelector<HTMLElement>(".dashboard");
    const header = dashboard?.querySelector("header");
    if (dashboard?.style.width && header) {
      header.style.width = "max-content";
      const headerWidth = Math.ceil(header.getBoundingClientRect().width) + 2;
      header.style.removeProperty("width");
      dashboard.style.width = `${Math.max(parseFloat(dashboard.style.width), headerWidth)}px`;
    }
    hideCoveredBadge();
    restoreActivity();
    scheduleActivityWidth();
  }
  // Measured right away: a hidden window gets no animation frames, and it stays hidden
  // until Rust knows the size.
  const box = app.firstElementChild?.getBoundingClientRect();
  if (!box) return;
  const size = `${mode}:${Math.ceil(box.width)}x${Math.ceil(box.height)}`;
  if (!modeChanged && size === reported) return;
  reported = size;
  invoke("panel_resized", { width: box.width, height: box.height });
}

function scheduleActivityWidth() {
  clearTimeout(resizeTimer);
  if (!activity.expanded || activity.period !== "all") {
    shownWeeks = 0;
    requestedWeeks = 0;
    return;
  }
  resizeTimer = setTimeout(async () => {
    const graph = app.querySelector<HTMLElement>(".activity-graph.weeks");
    if (!graph) return;
    const weeks = Math.max(1, Math.min(520, Math.floor((graph.clientWidth - 26) / 22)));
    if (weeks === shownWeeks || weeks === requestedWeeks) return;
    requestedWeeks = weeks;
    try {
      const result = await invoke<ActivityPanel>("activity_for_weeks", { weeks });
      if (requestedWeeks !== weeks || !activity.expanded || activity.period !== "all") return;
      activity = result;
      shownWeeks = weeks;
      requestedWeeks = 0;
      render();
    } catch (error) {
      requestedWeeks = 0;
      console.error("Could not resize activity graph", error);
    }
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

async function start() {
  await document.fonts.load('10px "JetBrains Mono"');
  const current = await invoke<{ mode: Mode; workWidth: number | null; providersAtOnce: number | null; hoverPill: boolean; floating: boolean; version: string; view: PanelView; update: typeof update }>(
    "current",
  );
  version = current.version;
  update = current.update;
  view = current.view;
  mode = current.mode;
  workWidth = current.workWidth;
  providersAtOnce = current.providersAtOnce;
  hoverPill = current.hoverPill;
  floating = current.floating;
  sizeMeters(view.longestResetText);
  render(true);
  loadActivity();

  await listen<PanelView>("view", async (event) => {
    const previous = view?.services.map(({ id }) => id).join(",");
    view = event.payload;
    if (previous !== view.services.map(({ id }) => id).join(",")) stopSlide();
    for (const id of chartModes.keys()) {
      if (!view.services.some((service) => service.id === id)) chartModes.delete(id);
    }
    render();
    if (mode === "dashboard" && activity.expanded &&
        (previous !== view.services.map(({ id }) => id).join(",") || view.services.some(({ id }) => reportsSpending(id)))) {
      const period = activity.period;
      const weeks = shownWeeks;
      const recent = weeks > 0
        ? await invoke<ActivityPanel>("activity_for_weeks", { weeks })
        : await invoke<ActivityPanel>("activity");
      if (mode === "dashboard" && activity.expanded && activity.period === period) {
        activity = recent;
        render();
      }
    }
  });
  await listen<{ enabled: boolean }>("hover-pill", (event) => {
    hoverPill = event.payload.enabled;
    render();
  });
  await listen<{ enabled: boolean }>("floating", (event) => {
    floating = event.payload.enabled;
    render();
  });
  await listen<typeof update>("update", (event) => {
    update = event.payload;
    render();
  });
  await listen<number | null>("providers-at-once", (event) => {
    stopSlide();
    providersAtOnce = event.payload;
    render();
  });
  await listen<number | null>("panel-work-width", (event) => {
    stopSlide();
    workWidth = event.payload;
    render();
  });
  await listen<{ mode: Mode; workWidth: number | null }>("panel-mode", (event) => {
    stopSlide();
    mode = event.payload.mode;
    workWidth = event.payload.workWidth;
    render(true);
    if (mode === "dashboard") loadActivity();
  });
  // The floating dashboard moves when dragged by anything but a button, as on macOS.
  app.addEventListener("mousedown", (event) => {
    if (!floating || mode !== "dashboard" || event.button !== 0) return;
    if ((event.target as Element).closest("button, a, input, summary")) return;
    invoke("start_drag");
  });
  reduceMotion.addEventListener("change", () => {
    stopSlide();
    render();
  });
  window.addEventListener("keydown", (event) => {
    if (event.key === "Escape") invoke("hide_panel");
  });
}

start();
