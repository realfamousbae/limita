import { expect, test } from "@playwright/test";
import { card, mockShell, services } from "./shell";

test("fold meters by the full caption or chevron, keeping primary limits visible", async ({ page }, info) => {
  const codex = card("codex");
  codex.name = "Codex Pro 100";
  codex.meters[0] = {
    ...codex.meters[0], title: "5 HOURS", foldKey: "5 HOURS", value: "∞", fill: 1, tone: "unlimited", caption: "UNLIMITED",
  };
  await mockShell(page, { floating: true }, [codex, "claude"]);
  await page.goto("/");
  const five = page.getByRole("button", { name: "Collapse 5 HOURS for Codex Pro 100" });
  await five.getByText("5 HOURS", { exact: true }).hover();
  await page.locator(".dashboard").screenshot({ path: info.outputPath("meter-labels.png") });
  await five.getByText("5 HOURS", { exact: true }).click({ position: { x: 2, y: 6 } });
  const restore = page.getByRole("button", { name: "Show 5 HOURS for Codex Pro 100" });
  await expect(restore).toBeFocused();
  await restore.getByText("5 HOURS", { exact: true }).click();
  await expect(five).toHaveAttribute("aria-expanded", "true");
  await page.getByText("FABLE 7 DAYS USED", { exact: true }).click();
  await expect(page.locator(".fold-meter[data-fold='claude.FABLE']")).toHaveCount(0);
  await page.locator(".folded-meter[data-fold='claude.FABLE'] .icon").click();
  await page.getByRole("button", { name: "Collapse FABLE 5 HOURS USED for Claude" }).locator(".icon").click();
  await page.getByText("CREDITS USED", { exact: true }).click();
  await expect(page.locator(".folded-meter")).toHaveText(["FABLE", "CREDITS"]);
  await page.getByText("7 DAYS LEFT", { exact: true }).click();
  await page.getByText("5 HOURS USED", { exact: true }).click();
  const calls = await page.evaluate(() => window.shell.calls.filter(({ name }) => name === "set_meter_collapsed"));
  expect(calls.map(({ args }) => [args.service, args.name, args.collapsed])).toEqual([
    ["codex", "5 HOURS", true], ["codex", "5 HOURS", false], ["claude", "FABLE", true],
    ["claude", "FABLE", false], ["claude", "FABLE", true], ["claude", "CREDITS", true],
  ]);
});

test("all eleven cards page and wrap, preserving menus and focus across a tick", async ({ page }, info) => {
  await mockShell(page);
  await page.goto("/");
  const headings = page.locator(".service-name-label");
  await expect(headings).toHaveText(["Claude", "Codex"]);
  await page.locator(".dashboard").screenshot({ path: info.outputPath("dashboard.png") });
  await page.keyboard.press("Tab");
  await expect(page.locator("#hover-pill")).toBeFocused();
  await page.locator("#options-claude").focus();
  await page.keyboard.press("Enter");
  await page.keyboard.press("ArrowDown");
  await expect(page.locator("#disconnect-claude")).toBeFocused();
  await page.evaluate(() => window.shell.emit("view", window.shell.current.view));
  await expect(page.locator("#disconnect-claude")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.locator("#options-claude")).toBeFocused();
  await expect(page.locator("#disconnect-claude")).not.toBeVisible();
  for (const id of services) {
    await expect(page.locator(".provider-track").first().locator("section").first()).toHaveClass(new RegExp(`\\b${id}\\b`));
    const column = page.locator(".provider-track").first().locator("section").first();
    await column.screenshot({ path: info.outputPath("cards", id + ".png") });
    await page.keyboard.press("ArrowRight");
  }
  await expect(headings).toHaveText(["Claude", "Codex"]);
  await page.keyboard.press("ArrowLeft");
  await expect(headings).toHaveText(["OpenRouter", "Claude"]);
});

test("fold groups and reach all content on a short work area", async ({ page }, info) => {
  await mockShell(page, { workWidth: 700, workHeight: 450, floating: true });
  await page.goto("/");
  const dashboard = page.locator(".dashboard");
  const fold = page.locator('.fold-meter[data-fold="claude.FABLE"]');
  await expect(fold).toHaveCount(2);
  await fold.first().focus();
  await page.keyboard.press("Space");
  await expect(fold).toHaveCount(0);
  await expect(page.locator(".folded-meter")).toHaveText("FABLE");
  await expect(page.locator(".folded-meter")).toBeFocused();
  await dashboard.screenshot({ path: info.outputPath("compact.png") });
  await page.keyboard.press("Enter");
  await expect(fold).toHaveCount(2);
  await page.evaluate(() => { window.shell.saveError = "Settings are read-only"; });
  await fold.first().click();
  await expect(page.getByRole("alert")).toContainText("Settings are read-only");
  await expect(fold).toHaveCount(2);
  await page.locator("#dismiss-error").click();
  await page.locator("#activity").click();
  await expect(page.locator("#calendar-claude")).toBeVisible();
  const box = (await dashboard.boundingBox())!;
  expect(box.width).toBeLessThanOrEqual(676);
  expect(box.height).toBeLessThanOrEqual(426);
  await page.locator("#calendar-claude").focus();
  expect(await page.locator(".dashboard-scroll").evaluate((region) => region.scrollTop)).toBeGreaterThan(0);
  await page.keyboard.press("Control+r");
  await page.keyboard.press("Control+,");
  await page.keyboard.press("Control+Alt+c");
  await page.keyboard.press("Escape");
  const calls = await page.evaluate(() => window.shell.calls);
  expect(calls.map(({ name }) => name)).toEqual(expect.arrayContaining(["refresh", "open_settings", "center_floating", "hide_panel"]));
  expect(calls.some(({ name, args }) => name === "activity" && args.force)).toBe(true);
  expect(calls.some(({ name }) => name === "toggle_floating")).toBe(false);
  expect(calls.filter(({ name }) => name === "panel_resized").every(({ args }) => args.revision === 1)).toBe(true);
});

test("Activity shows money for a provider without tokens", async ({ page }) => {
  await mockShell(page, {}, ["qwen-api"]);
  await page.goto("/");
  await page.locator("#activity").click();
  await expect(page.locator("#chart-qwen-api-money")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#chart-qwen-api-tokens")).toHaveCount(0);
});

test("Activity uses cached data for updates, keyboard periods and per-service model charts", async ({ page }, info) => {
  await mockShell(page, {}, ["codex", "openrouter"]);
  await page.goto("/");
  await page.evaluate(() => { window.shell.activity.loading = true; });
  await page.locator("#activity").click();
  await expect(page.getByRole("status")).toHaveText("Reading logs…");
  await page.evaluate(() => {
    window.shell.activity.loading = false;
    window.shell.emit("activity-changed");
  });
  await expect(page.getByRole("status")).toHaveCount(0);
  await expect(page.locator("#chart-openrouter-tokens")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".spending.openrouter")).toContainText("TOTAL TOKENS");
  await expect(page.locator(".spend-segment")).toHaveCount(7);
  await page.locator(".spend-bar").first().focus();
  await expect(page.locator(".spend-detail")).toContainText("3,000 · Model B 2,000 · Model A 1,000");
  await page.locator("#chart-openrouter-money").click();
  await expect(page.locator(".spending.openrouter")).toContainText("TOTAL COST");
  await page.locator("#chart-openrouter-money").focus();
  await page.keyboard.press("ArrowLeft");
  await expect(page.locator("#chart-openrouter-models")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".spend-segment")).toHaveCount(14);
  await page.locator(".spend-bar").first().focus();
  await expect(page.locator(".spend-detail")).toContainText("Model A");
  const height = (await page.locator(".dashboard").boundingBox())!.height;
  await page.locator("#calendar-codex").focus();
  await page.keyboard.press("ArrowLeft");
  await expect(page.locator(".cell.hovered")).toHaveAttribute("data-key", "2026-12-06");
  await page.evaluate(() => window.shell.emit("view", window.shell.current.view));
  await expect(page.locator("#calendar-codex")).toBeFocused();
  await expect(page.locator(".cell.hovered")).toHaveAttribute("data-key", "2026-12-06");
  expect((await page.locator(".dashboard").boundingBox())!.height).toBe(height);
  await page.locator(".dashboard").screenshot({ path: info.outputPath("activity.png") });
  await page.locator("#period-week").focus();
  await page.keyboard.press("ArrowRight");
  await expect(page.locator("#period-month")).toHaveAttribute("aria-pressed", "true");
  const calls = await page.evaluate(() => window.shell.calls.map(({ name }) => name));
  expect(calls.filter((name) => name === "activity")).toHaveLength(1);
  expect(calls).toContain("activity_for_weeks");
});

test("hidden startup and stale presentation responses cannot resurrect a panel", async ({ page }) => {
  await mockShell(page, { mode: "hidden", takesFocus: false });
  await page.goto("/");
  await page.waitForFunction(() => window.shell.calls.some(({ name }) => name === "current"));
  await page.evaluate(() => {
    const { current, emit } = window.shell;
    current.mode = "pill";
    current.revision++;
    emit("panel-mode", current);
  });
  await expect(page.locator(".pill")).toContainText("+6");
  await page.evaluate(() => {
    const shell = window.shell;
    shell.pauseCurrent = true;
    shell.current.mode = "dashboard";
    shell.current.revision++;
    shell.emit("panel-mode", shell.current);
  });
  await page.waitForFunction(() => Boolean(window.shell.resume));
  await page.evaluate(() => {
    const { current, emit, resume } = window.shell;
    current.mode = "hidden";
    current.revision++;
    emit("panel-mode", current);
    emit("panel-mode", { ...current, mode: "dashboard", revision: 3 });
    resume!();
  });
  await expect(page.locator("#app")).toBeEmpty();
  const calls = await page.evaluate(() => window.shell.calls);
  expect(calls[0].name).toBe("panel_ready");
  expect(calls.filter(({ name }) => name === "activity")).toHaveLength(0);
  expect(calls.some(({ name, args }) => name === "panel_hidden" && args.revision === 4)).toBe(true);
});

test("All keeps the measured week count on a cache notification and resizes without scans", async ({ page }) => {
  await mockShell(page, {}, ["codex"]);
  await page.goto("/");
  await page.locator("#activity").waitFor();
  await page.evaluate(() => {
    const { activity } = window.shell;
    activity.period = "all";
    const grid = activity.grids[0];
    grid.layout = "weeks";
    grid.cells = grid.cells[0].map((cell) => [cell]);
    grid.columnLabels = ["DEC"];
    grid.rowLabels = ["MON", null, "WED", null, "FRI", null, null];
  });
  await page.locator("#activity").click();
  await page.waitForFunction(() => window.shell.calls.some(({ name, args }) => name === "activity_for_weeks" && args.weeks));
  await page.evaluate(() => window.shell.emit("activity-changed"));
  const widths = () => page.evaluate(() => window.shell.calls.filter(({ name }) => name === "activity_for_weeks").map(({ args }) => Number(args.weeks)));
  await expect.poll(widths).toHaveLength(2);
  const [first, second] = await widths();
  expect(second).toBe(first);
  await page.evaluate(() => {
    const { current, emit } = window.shell;
    current.workWidth = 405;
    current.revision++;
    emit("panel-mode", current);
  });
  await expect.poll(widths).toHaveLength(3);
  expect((await widths())[2]).toBeLessThan(first);
  expect(await page.evaluate(() => window.shell.calls.filter(({ name }) => name === "activity").length)).toBe(1);
});

test("changing screens interrupts a slide safely", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await mockShell(page);
  await page.goto("/");
  await page.locator("#next-provider").waitFor();
  await page.evaluate(() => {
    document.getElementById("next-provider")!.click();
    const { current, emit } = window.shell;
    current.workWidth = 720;
    current.revision++;
    emit("panel-mode", current);
  });
  await expect(page.locator(".service-name-label")).toHaveCount(1);
  await expect(page.locator(".provider-track[inert]")).toHaveCount(0);
  await page.locator("#next-provider").click();
  await expect(page.locator(".service-name-label")).toHaveText(["Codex"]);
  await page.evaluate(() => {
    const { current, emit } = window.shell;
    current.mode = "hidden";
    current.revision++;
    emit("panel-mode", current);
  });
  await expect(page.locator("#app")).toBeEmpty();
  await page.waitForFunction(() => window.shell.calls.some(({ name, args }) => name === "panel_hidden" && args.revision === 3));
});

test("an update during the opening spring never resizes the native window to a scaled box", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.addInitScript(() => {
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (frames, options) {
      const result = animate.call(this, frames, options);
      if (this.id === "app" && result.effect?.getTiming().duration === 280) {
        result.pause();
        result.currentTime = 5;
      }
      return result;
    };
  });
  await mockShell(page);
  await page.goto("/");
  await expect(page.locator(".dashboard")).toBeVisible();
  const result = await page.evaluate(() => {
    const shell = window.shell;
    const animation = document.querySelector("#app")!.getAnimations()[0];
    const box = document.querySelector<HTMLElement>(".dashboard")!;
    const scaled = box.getBoundingClientRect().width;
    shell.emit("view", shell.current.view);
    animation.finish();
    shell.emit("view", shell.current.view);
    return { scaled, natural: box.offsetWidth || document.querySelector<HTMLElement>(".dashboard")!.offsetWidth,
      widths: shell.calls.filter(({ name }) => name === "panel_resized").map(({ args }) => args.width) };
  });
  expect(result.scaled).toBeLessThan(result.natural);
  expect(result.widths).toEqual([result.natural]);
});

for (const dpi of [1, 1.25, 1.5, 1.75, 2]) {
  test.describe("dashboard at " + dpi * 100 + "%", () => {
    test.use({ deviceScaleFactor: dpi });
    test("keeps the fixed header in the work area on a short screen", async ({ page }) => {
      const workWidth = 1366 / dpi;
      const workHeight = 720 / dpi;
      await mockShell(page, { workWidth, workHeight });
      await page.goto("/");
      const panel = page.locator(".dashboard");
      await expect(panel).toBeVisible();
      const bounds = (await panel.boundingBox())!;
      expect(bounds.width * dpi).toBeLessThanOrEqual(1366);
      expect(bounds.height * dpi).toBeLessThanOrEqual(720);
      const control = page.locator("#hover-pill");
      const before = (await control.boundingBox())!;
      await page.locator(".dashboard-scroll").evaluate((region) => region.scrollTop = region.scrollHeight);
      expect((await control.boundingBox())!.y).toBe(before.y);
    });
  });
}
