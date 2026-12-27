// The Settings window: General, Dashboard, Providers, Shortcuts and Updates, as on macOS
// (`SettingsView.swift`). Changes apply at once; Rust owns every value and sends the
// whole state back after each change (`settings_window.rs`).

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { icons } from "./icons";
import { providerUsesSettings, reportsSpending } from "./view";
import type { Holiday, Service } from "./view";

type Tab = "general" | "dashboard" | "providers" | "shortcuts" | "updates";

const TABS: { id: Tab; title: string }[] = [
  { id: "general", title: "General" },
  { id: "dashboard", title: "Dashboard" },
  { id: "providers", title: "Providers" },
  { id: "shortcuts", title: "Shortcuts" },
  { id: "updates", title: "Updates" },
];

interface IntervalPicker {
  label: string;
  hint: string;
  selected: number;
  choices: { seconds: number; label: string }[];
}

interface Provider {
  id: Service;
  name: string;
  enabled: boolean;
  status: string;
  failed: boolean;
  setupMessage: string | null;
  interval: IntervalPicker | null;
}

interface Shortcut {
  id: string;
  title: string;
  text: string;
  off: boolean;
  isDefault: boolean;
  defaultText: string;
  failed: boolean;
}

interface SettingsState {
  saveError?: string | null;
  providersAtOnce: number | null;
  general: { hoverPill: boolean; floating: boolean; holiday: Holiday; launchAtLogin: boolean; resetNotifications: boolean; balanceAlerts: boolean };
  providers: Provider[];
  deepseek: { keyHint: string | null; fake: boolean; lowBalance: string | null; currency: string };
  shortcuts: Shortcut[];
  updates: {
    version: string;
    autoCheck: boolean;
    checking: boolean;
    status: string;
    available: string | null;
    installing: boolean;
    error: string | null;
  };
}

const root = document.getElementById("settings")!;
let state: SettingsState | null = null;
let commandError: string | null = null;
/** Rust names the tab to open on (`settings_window.rs`, `open`). */
let tab: Tab = tabFrom((window as { __LIMITA_SETTINGS_TAB__?: string }).__LIMITA_SETTINGS_TAB__ ?? location.hash) ?? "general";

// What the user is in the middle of, kept across re-renders.
let keyDraft = "";
let replacingKey = false;
let checkingKey = false;
let keyError: string | null = null;
/** The low-balance field as typed, until it is applied; `null` shows the stored value. */
let thresholdDraft: string | null = null;
/** The shortcut being recorded, and why the last key press was not taken. */
let recording: string | null = null;
let recordError: string | null = null;
let recorderSession = 0;
let recordingPending = false;

function tabFrom(text: string): Tab | null {
  const id = text.replace(/^#/, "");
  return TABS.some((t) => t.id === id) ? (id as Tab) : null;
}

/** Builds an element; strings become text, so nothing from Rust is parsed as HTML. */
function el(tag: string, className = "", ...children: (Node | string | null | false | undefined)[]): HTMLElement {
  const node = document.createElement(tag);
  if (className) node.className = className;
  for (const child of children) {
    if (child === null || child === false || child === undefined) continue;
    node.append(child);
  }
  return node;
}

function icon(name: keyof typeof icons): HTMLElement {
  const node = el("span", "icon");
  node.innerHTML = icons[name];
  return node;
}

function button(text: string | Node, className: string, onClick: () => void, disabled = false): HTMLButtonElement {
  const node = el("button", className, text) as HTMLButtonElement;
  node.disabled = disabled;
  node.addEventListener("click", onClick);
  return node;
}

/** A switch with its title and what it does. */
function toggle(title: string, detail: string, checked: boolean, change: (on: boolean) => Promise<unknown>): HTMLElement {
  const input = document.createElement("input");
  input.type = "checkbox";
  input.className = "switch";
  input.id = `switch-${title.toLowerCase().replace(/ /g, "-")}`;
  input.checked = checked;
  input.addEventListener("click", (event) => {
    if (input.getAttribute("aria-busy") === "true") event.preventDefault();
  });
  input.addEventListener("change", async () => {
    input.setAttribute("aria-busy", "true");
    commandError = null;
    try {
      await change(input.checked);
    } catch (error) {
      commandError = String(error);
      render();
    } finally {
      input.removeAttribute("aria-busy");
    }
  });
  return el("label", "row", el("div", "row-text", el("div", "row-title", title), el("div", "row-detail", detail)), input);
}

function row(title: string, detail: string | null, ...controls: (Node | null | false)[]): HTMLElement {
  return el("div", "row", el("div", "row-text", el("div", "row-title", title), detail && el("div", "row-detail", detail)), el("div", "row-controls", ...controls));
}

function section(title: string | null, ...rows: (Node | null | false)[]): HTMLElement {
  return el("section", "group", title && el("h2", "group-title", title), el("div", "group-body", ...rows));
}

function badge(service: Service): HTMLElement {
  if (providerUsesSettings(service)) return el("span", "badge external", reportsSpending(service) ? "$" : "◷");
  const img = document.createElement("img");
  img.className = "logo";
  img.src = `/logos/${service}.png`;
  img.alt = "";
  return el("span", `badge ${service}`, img);
}

// MARK: - General

function general(s: SettingsState): HTMLElement[] {
  const g = s.general;
  return [
    section(
      "Dashboard",
      toggle("Hover pill", "Rest the cursor near the middle of the top edge of a screen to see your limits.", g.hoverPill, (on) =>
        invoke("set_hover_pill", { enabled: on }),
      ),
      toggle("Floating window", "Keep the dashboard above other windows. Drag it to move it, or press Ctrl+Alt+C in the dashboard to center it.", g.floating, (on) =>
        invoke("set_floating", { enabled: on }),
      ),
      g.holiday.inSeason && toggle("Holiday look", "Snow on the dashboard and the pill, from December 1 to January 14.", g.holiday.enabled, (on) =>
        invoke("set_holiday_decor", { enabled: on }),
      ),
      toggle("Launch at login", "Limita starts with Windows and waits in the tray.", g.launchAtLogin, (on) =>
        invoke("set_launch_at_login", { enabled: on }),
      ),
    ),
    section(
      "Notifications",
      toggle("Limit resets", "A notification when Claude or Codex limits reset early.", g.resetNotifications, (on) =>
        invoke("set_reset_notifications", { enabled: on }),
      ),
      toggle("Low DeepSeek balance", "A notification when the balance drops below your alert, or runs out.", g.balanceAlerts, (on) =>
        invoke("set_balance_alerts", { enabled: on }),
      ),
    ),
  ];
}

function dashboard(s: SettingsState): HTMLElement[] {
  const select = document.createElement("select");
  select.id = "providers-at-once";
  select.setAttribute("aria-label", "Providers at once");
  select.append(new Option("All", ""));
  const connected = s.providers.filter((provider) => provider.enabled).length;
  const counts = new Set(Array.from({ length: Math.max(1, connected) }, (_, index) => index + 1));
  if (s.providersAtOnce !== null) counts.add(s.providersAtOnce);
  for (const count of [...counts].sort((a, b) => a - b)) select.append(new Option(String(count), String(count)));
  select.value = s.providersAtOnce === null ? "" : String(s.providersAtOnce);
  select.addEventListener("change", () =>
    invoke("set_providers_at_once", { count: select.value ? Number(select.value) : null }),
  );
  return [section(null, row("Providers at once", "The dashboard shows as many full-size cards as fit on the screen.", select))];
}

// MARK: - Providers

function providers(s: SettingsState): HTMLElement[] {
  return s.providers.map((provider) => {
    const action = provider.enabled
      ? button("Disconnect", "button", () => invoke("disconnect", { service: provider.id }))
      : (provider.id === "deepseek" || providerUsesSettings(provider.id))
        ? null
        : button("Connect", "button primary", () => invoke("connect", { service: provider.id }));
    if (action) {
      action.id = `connection-${provider.id}`;
      action.setAttribute("aria-label", `${action.textContent} ${provider.name}`);
      action.disabled = saving.has(provider.id) || (provider.id === "opencode-api" && openCodeSignIn);
    }
    const status = el("div", `row-detail${provider.failed ? " failed" : ""}`, provider.status);
    status.id = `status-${provider.id}`;
    const head = el(
      "div",
      "provider-head",
      badge(provider.id),
      el("div", "row-text", el("div", "provider-name", provider.name), status),
      action,
    );
    const rows: (HTMLElement | null)[] = [head];
    if (provider.id === "deepseek") {
      rows.push(...deepseekRows(s, provider));
    } else if (providerUsesSettings(provider.id)) {
      rows.push(externalProvider(provider));
    }
    if (provider.id !== "deepseek" && provider.setupMessage) {
      rows.push(el("div", "row", el("p", "message", provider.setupMessage), button("OK", "button", () => invoke("dismiss_setup"))));
    }
    if (provider.interval) rows.push(intervalRow(provider.id, provider.interval));
    const group = section(null, ...rows);
    group.setAttribute("aria-label", provider.name);
    return group;
  });
}

let openCodeSignIn = false;
let openCodeCode: string | null = null;
const externalErrors = new Map<Service, string>();
const saving = new Set<Service>();

// Keep unsent credentials in their password inputs only, never in the Settings
// snapshot, storage, URLs or events. Drop these nodes on success/cancel/close.
const connectionFields = new Map<Service, { key: HTMLInputElement; workspace: HTMLInputElement; editing: boolean }>();

function clearConnection(service: Service) {
  const fields = connectionFields.get(service);
  if (fields) fields.key.value = fields.workspace.value = "";
  connectionFields.delete(service);
  externalErrors.delete(service);
}

function externalProvider(provider: Provider): HTMLElement {
  const node = el("div", "external-provider");
  const actions = el("div", "provider-actions");
  const open = button(provider.id === "zai-api" ? "Open billing" : "Provider setup", "link",
    () => invoke("open_link", { link: provider.id }));
  open.append(icon("external"));
  const help = (hint: string) => el("div", "provider-help", hint && el("p", "row-detail", hint), open);
  if (provider.id === "zai-api") {
    const error = el("p", "row-detail failed", externalErrors.get(provider.id) ?? "");
    error.setAttribute("role", "status");
    const run = async (command: string) => {
      if (saving.has(provider.id)) return;
      saving.add(provider.id);
      externalErrors.delete(provider.id);
      render();
      try { await invoke(command); }
      catch (failure) { externalErrors.set(provider.id, String(failure)); }
      saving.delete(provider.id);
      await load();
    };
    actions.append(
      button("Sign in to Z.ai", "button", () => run("begin_zai_sign_in"), saving.has(provider.id)),
      button(provider.enabled ? "Reconnect" : "Finish connection", "button primary", () => run("finish_zai_sign_in"), saving.has(provider.id)),
    );
    node.append(actions, error, help("Sign in to Z.ai and return here once Billing opens."));
    return node;
  }
  if (provider.id === "opencode-api") {
    const auth = button(openCodeSignIn ? "Cancel sign-in" : "Sign in to OpenCode", "button", async () => {
      if (openCodeSignIn) {
        await invoke("cancel_opencode_sign_in");
        return;
      }
      openCodeSignIn = true;
      externalErrors.delete(provider.id);
      render();
      try {
        openCodeCode = await invoke<string>("begin_opencode_sign_in");
        render();
        await invoke("finish_opencode_sign_in");
        clearConnection(provider.id);
      } catch (failure) {
        externalErrors.set(provider.id, String(failure));
      } finally {
        openCodeCode = null;
        openCodeSignIn = false;
        await load();
      }
    }, saving.has(provider.id));
    auth.id = "opencode-sign-in";
    actions.append(auth);
  }
  const cli = provider.id.startsWith("qwen-");
  let fields = connectionFields.get(provider.id);
  if (!fields) {
    const key = document.createElement("input");
    key.id = `key-${provider.id}`;
    key.type = "password";
    key.autocomplete = "off";
    key.placeholder = "API key";
    key.setAttribute("aria-label", `${provider.name} API key`);
    const workspace = document.createElement("input");
    workspace.id = `workspace-${provider.id}`;
    workspace.placeholder = provider.id === "qwen-api" ? "CLI profile (optional)" : "Workspace ID";
    workspace.setAttribute("aria-label", `${provider.name} ${workspace.placeholder}`);
    fields = { key, workspace, editing: false };
    connectionFields.set(provider.id, fields);
  }
  const { key, workspace } = fields;
  const busy = saving.has(provider.id) || (provider.id === "opencode-api" && openCodeSignIn);
  key.disabled = workspace.disabled = busy;
  const form = el("div", "external-provider-form");
  const connect = button(provider.enabled ? "Save connection" : "Connect", "button primary", async () => {
    if (busy || saving.has(provider.id) || (!cli && !key.value.trim())) return;
    saving.add(provider.id);
    externalErrors.delete(provider.id);
    render();
    try {
      await invoke("connect_provider", { service: provider.id, key: key.value, workspace: workspace.value });
      clearConnection(provider.id);
    } catch (error) {
      externalErrors.set(provider.id, String(error));
    } finally {
      saving.delete(provider.id);
      await load();
    }
  }, busy || (!cli && !key.value.trim()));
  connect.id = `save-${provider.id}`;
  connect.setAttribute("aria-label", `${connect.textContent} ${provider.name}`);
  key.oninput = () => { connect.disabled = busy || !key.value.trim(); };
  form.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && event.target instanceof HTMLInputElement && !event.isComposing) connect.click();
  });
  if (!cli) form.append(key);
  if (provider.id === "qwen-api" || provider.id === "opencode-api") form.append(workspace);
  form.append(connect);
  form.hidden = provider.enabled && !fields.editing;
  if (provider.enabled) {
    const edit = button(fields.editing ? "Cancel" : "Change connection", "button", () => {
      const startEditing = !fields.editing;
      if (startEditing) fields.editing = true;
      else clearConnection(provider.id);
      render();
      if (startEditing) document.getElementById(cli ? workspace.id : key.id)?.focus();
    }, busy);
    edit.id = `edit-${provider.id}`;
    actions.append(edit);
  }
  if (actions.childElementCount) node.append(actions);
  if (provider.id === "opencode-api" && openCodeCode) {
    node.append(el("p", "row-detail", `OpenCode sign-in code: ${openCodeCode}`));
  }
  const message = el("p", "row-detail failed", externalErrors.get(provider.id) ?? "");
  message.setAttribute("role", "status");
  const hint = provider.id === "qwen-api" ? "Use an Alibaba Cloud CLI profile with read access to billing."
    : cli ? "Install Bailian CLI and sign in to the international console."
    : provider.id === "openrouter" ? "A Management key also shows account credits and model history."
    : provider.id === "opencode-api" ? "Use a Console key with Usage read access." : "";
  node.append(form, message, help(hint));
  return node;
}

function intervalRow(service: Service, picker: IntervalPicker): HTMLElement {
  const select = document.createElement("select");
  select.id = `interval-${service}`;
  select.setAttribute("aria-label", picker.label);
  for (const choice of picker.choices) {
    const option = document.createElement("option");
    option.value = String(choice.seconds);
    option.textContent = choice.label;
    option.selected = Math.abs(choice.seconds - picker.selected) < 0.5;
    select.append(option);
  }
  select.addEventListener("change", () => invoke("set_live_interval", { service, seconds: Number(select.value) }));
  return row(picker.label, picker.hint, select);
}

/** The API key and the low-balance alert. */
function deepseekRows(s: SettingsState, provider: Provider): HTMLElement[] {
  const rows: HTMLElement[] = [];
  if (provider.enabled && !replacingKey) {
    const stored = s.deepseek.keyHint
      ? el("span", "key-hint", s.deepseek.keyHint)
      : el("span", "row-detail", s.deepseek.fake ? "Not needed for the fake server" : "Stored in the Credential Manager");
    rows.push(row("API key", null, stored, button("Replace…", "button", () => ((replacingKey = true), render()))));
  } else {
    rows.push(keyEntry(provider.enabled));
  }
  if (provider.setupMessage) rows.push(el("p", "message failed", provider.setupMessage));
  if (provider.enabled) {
    const input = document.createElement("input");
    input.id = "low-balance";
    input.setAttribute("aria-label", "Low balance alert");
    input.className = "amount";
    input.inputMode = "decimal";
    input.placeholder = "Off";
    input.value = thresholdDraft ?? s.deepseek.lowBalance ?? "";
    input.addEventListener("input", () => (thresholdDraft = input.value));
    input.addEventListener("change", () => {
      const amount = input.value;
      thresholdDraft = null;
      invoke("set_low_balance", { amount });
    });
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter") input.blur();
    });
    rows.push(
      row(
        "Low balance alert",
        "At or below this the dot turns red and, if notifications are on, you are told once. Empty turns it off.",
        input,
        el("span", "row-detail", s.deepseek.currency),
      ),
    );
  }
  return rows;
}

function keyEntry(connected: boolean): HTMLElement {
  const input = document.createElement("input");
  input.id = "deepseek-key";
  input.setAttribute("aria-label", "DeepSeek API key");
  input.type = "password";
  input.className = "key";
  input.placeholder = "sk-…";
  input.autocomplete = "off";
  input.spellcheck = false;
  input.value = keyDraft;
  input.disabled = checkingKey;
  const submit = button(connected ? "Save Key" : "Connect", "button primary", connectKey, checkingKey || keyDraft.trim() === "");
  input.addEventListener("input", () => {
    keyDraft = input.value;
    submit.disabled = checkingKey || keyDraft.trim() === "";
  });
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter") connectKey();
  });
  const cancel =
    replacingKey &&
    button("Cancel", "button", () => {
      replacingKey = false;
      keyDraft = "";
      keyError = null;
      render();
    });
  const link = button("Create a key", "link", () => invoke("open_link", { link: "deepseek-keys" }));
  return el(
    "div",
    "key-entry",
    el("div", "key-line", input, checkingKey && el("span", "spinner"), submit, cancel),
    keyError && el("p", "message failed", keyError),
    el("p", "row-detail", "The key is checked with DeepSeek, then kept in the Windows Credential Manager. ", link),
  );
}

async function connectKey() {
  if (checkingKey || keyDraft.trim() === "") return;
  checkingKey = true;
  keyError = null;
  render();
  try {
    await invoke("connect_deepseek", { key: keyDraft });
    keyDraft = "";
    replacingKey = false;
  } catch (error) {
    keyError = String(error);
  }
  checkingKey = false;
  await load();
}

// MARK: - Shortcuts

function shortcuts(s: SettingsState): HTMLElement[] {
  return [
    section(
      null,
      ...s.shortcuts.map((shortcut) => {
        const isRecording = recording === shortcut.id;
        const recorder = button(isRecording ? "Press keys…" : shortcut.text, `button recorder${isRecording ? " recording" : ""}`, () =>
          isRecording ? stopRecording() : startRecording(shortcut.id),
        );
        recorder.id = `record-${shortcut.id}`;
        recorder.setAttribute("aria-label", `${shortcut.title}, ${recorder.textContent}`);
        const off = button(icon("close"), "button icon-button", () => invoke("clear_hotkey", { action: shortcut.id }), shortcut.off);
        off.id = `clear-${shortcut.id}`;
        off.title = "Turn this shortcut off";
        const reset = button(icon("reset"), "button icon-button", () => invoke("reset_hotkey", { action: shortcut.id }), shortcut.isDefault);
        reset.id = `reset-${shortcut.id}`;
        reset.title = `Back to ${shortcut.defaultText}`;
        const problem = isRecording && recordError ? recordError : shortcut.failed ? "Another app uses this shortcut; pick another one." : null;
        return el(
          "div",
          "row",
          el("div", "row-text", el("div", "row-title", shortcut.title), problem && el("div", "row-detail failed", problem)),
          el("div", "row-controls", recorder, off, reset),
        );
      }),
    ),
    el("p", "footnote", "Shortcuts work from any app. Click one and press the new keys with Ctrl, Alt or Win; Esc cancels."),
  ];
}

const MODIFIER_KEYS = ["Control", "Alt", "AltGraph", "Shift", "Meta", "OS"];

function onRecordKey(event: KeyboardEvent) {
  if (!recording) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.key === "Escape") {
    stopRecording();
    return;
  }
  if (MODIFIER_KEYS.includes(event.key) || event.repeat || recordingPending) return;
  const action = recording;
  const session = recorderSession;
  recordingPending = true;
  invoke("set_hotkey", {
    action,
    keyCode: event.keyCode,
    ctrl: event.ctrlKey,
    alt: event.altKey,
    shift: event.shiftKey,
    win: event.metaKey,
  })
    .then(() => { if (recorderSession === session) stopRecording(); })
    .catch((error) => {
      if (recorderSession !== session) return;
      recordingPending = false;
      recordError = String(error);
      render();
    });
}

function startRecording(action: string) {
  // Switching recorders keeps registration suspended, without racing a
  // resume command against a second suspend.
  if (!recording) invoke("suspend_hotkeys", { suspended: true });
  ++recorderSession;
  recordingPending = false;
  recording = action;
  recordError = null;
  window.addEventListener("keydown", onRecordKey, true);
  render();
}

function stopRecording() {
  if (!recording) return;
  ++recorderSession;
  recording = null;
  recordError = null;
  window.removeEventListener("keydown", onRecordKey, true);
  invoke("suspend_hotkeys", { suspended: false });
  render();
}

// MARK: - Updates

function updates(s: SettingsState): HTMLElement[] {
  const u = s.updates;
  const rows: (HTMLElement | null)[] = [
    row("Version", null, el("span", "row-detail", u.version)),
    toggle(
      "Check for updates automatically",
      "Asks GitHub every 3 hours. Updates are signed and installed only when you click Install.",
      u.autoCheck,
      (on) => invoke("set_auto_update", { enabled: on }),
    ),
    row(
      u.status,
      null,
      u.checking && el("span", "spinner"),
      button("Check Now", "button", () => invoke("check_updates"), u.checking || u.installing),
    ),
  ];
  if (u.available) {
    const notes = button("Release notes", "link", () => invoke("open_link", { link: "release-notes" }));
    rows.push(
      el(
        "div",
        "row",
        el("div", "row-text", el("div", "row-title", `Limita ${u.available} is out`), notes),
        el("div", "row-controls", button(u.installing ? "Installing…" : "Install and Relaunch", "button primary", () => invoke("install_update"), u.installing || u.checking)),
      ),
    );
  }
  if (u.error) rows.push(el("p", "message failed", `Update failed: ${u.error}`));
  return [section(null, ...rows)];
}

// MARK: - Rendering

function selectTab(next: Tab) {
  if (next === tab) return;
  stopRecording();
  tab = next;
  history.replaceState(null, "", `#${tab}`);
  invoke("remember_settings_tab", { tab });
  render();
  document.getElementById(`tab-${tab}`)?.focus();
  if (tab === "providers" || tab === "updates") load(false);
}

function tabBar(): HTMLElement {
  const bar = el("nav", "tabs");
  bar.setAttribute("role", "tablist");
  bar.setAttribute("aria-label", "Settings");
  for (const { id, title } of TABS) {
    const item = button(title, id === tab ? "tab selected" : "tab", () => selectTab(id));
    item.id = `tab-${id}`;
    item.tabIndex = id === tab ? 0 : -1;
    item.setAttribute("role", "tab");
    item.setAttribute("aria-selected", String(id === tab));
    item.setAttribute("aria-controls", "settings-page");
    bar.append(item);
  }
  bar.addEventListener("keydown", (event) => {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    const step = event.key === "ArrowRight" ? 1 : -1;
    const index = TABS.findIndex(({ id }) => id === tab);
    selectTab(TABS[(index + step + TABS.length) % TABS.length].id);
    event.preventDefault();
  });
  return bar;
}

function render() {
  if (!state) return;
  // Re-rendering replaces the fields; the one being typed in keeps its focus and caret.
  const focused = document.activeElement as HTMLInputElement | null;
  const focusId = focused?.id;
  const selection = focusId && "selectionStart" in focused! ? [focused!.selectionStart, focused!.selectionEnd] : null;
  const page = document.querySelector<HTMLElement>(".content");
  const scroll = page?.dataset.tab === tab ? page.scrollTop : 0;

  const pages: Record<Tab, (s: SettingsState) => HTMLElement[]> = { general, dashboard, providers, shortcuts, updates };
  const content = el("main", "content", ...pages[tab](state));
  content.id = "settings-page";
  content.dataset.tab = tab;
  content.setAttribute("role", "tabpanel");
  content.setAttribute("aria-labelledby", `tab-${tab}`);
  const notice = state.saveError || commandError;
  const error = el("p", "save-error", notice);
  error.setAttribute("role", "alert");
  error.hidden = !notice;
  root.replaceChildren(tabBar(), error, content);
  content.scrollTop = scroll;

  if (focusId) {
    const again = document.getElementById(focusId) as HTMLInputElement | null;
    if (again && !again.disabled) {
      again.focus({ preventScroll: true });
      if (selection && typeof again.setSelectionRange === "function") {
        try {
          again.setSelectionRange(selection[0], selection[1]);
        } catch {
          // Not a text field.
        }
      }
    }
  }
}

let loading = false;
let reloadAfter: boolean | undefined;

// A countdown tick only changes labels. Keep native input selection, IME
// composition, open selects and partially typed values untouched in that case.
function samePage(a: SettingsState, b: SettingsState) {
  const relevant = (s: SettingsState) => {
    if (tab === "providers") return [s.deepseek, s.providers.map(({ id, enabled, setupMessage, interval }) =>
      [id, enabled, setupMessage, interval])];
    if (tab === "general") return s.general;
    if (tab === "dashboard") return [s.providersAtOnce, s.providers.filter((p) => p.enabled).length];
    return s[tab];
  };
  return a.saveError === b.saveError && JSON.stringify(relevant(a)) === JSON.stringify(relevant(b));
}

/** Reads the whole state from Rust; changes that arrive meanwhile read it once more. */
async function load(force = true) {
  if (loading) {
    reloadAfter = reloadAfter || force;
    return;
  }
  loading = true;
  try {
    const next = await invoke<SettingsState>("settings_state");
    const stable = !force && state && samePage(state, next);
    for (const provider of next.providers) {
      if (!provider.enabled && state?.providers.some((p) => p.id === provider.id && p.enabled)) {
        clearConnection(provider.id);
        if (provider.id === "deepseek") {
          keyDraft = "";
          thresholdDraft = keyError = null;
          replacingKey = false;
        }
      }
    }
    state = next;
    if (stable && tab === "providers") {
      for (const provider of next.providers) {
        const status = document.getElementById(`status-${provider.id}`);
        if (!status) continue;
        status.textContent = provider.status;
        status.classList.toggle("failed", provider.failed);
      }
    } else if (!stable) render();
  } finally {
    loading = false;
  }
  if (reloadAfter !== undefined) {
    const forceReload = reloadAfter;
    reloadAfter = undefined;
    load(forceReload);
  }
}

async function start() {
  await Promise.all([
    ...["settings-changed", "hover-pill", "floating", "holiday"].map((event) => listen(event, () => load(false))),
    listen("view", () => { if (tab === "providers") load(false); }),
    listen("update", () => { if (tab === "updates") load(false); }),
    listen<string>("settings-tab", (event) => {
      const next = tabFrom(event.payload);
      if (next) selectTab(next);
    }),
  ]);
  window.addEventListener("blur", () => stopRecording());
  window.addEventListener("keydown", (event) => {
    if (event.defaultPrevented || recording) return;
    // Suppress the webview reload shortcut while editing credentials.
    if (event.ctrlKey && event.code === "KeyR") event.preventDefault();
  });
  await load();
}

start();
