import { expect, test } from "@playwright/test";
import { mockShell } from "./shell";

test.use({ viewport: { width: 600, height: 620 } });

test("provider actions leave space between buttons, hints and links", async ({ page }, info) => {
  await mockShell(page, {}, ["opencode-api"]);
  await page.goto("/settings.html#providers");
  for (const width of [600, 520]) {
    await page.setViewportSize({ width, height: 620 });
    for (const name of ["Z.ai API", "OpenCode API"]) {
      const card = page.getByRole("region", { name, exact: true });
      const actions = card.locator(".provider-actions button");
      await expect(actions).toHaveCount(2);
      await card.scrollIntoViewIfNeeded();
      const [first, second] = await actions.evaluateAll((buttons) => buttons.map((b) => b.getBoundingClientRect()));
      expect(second.left - first.right).toBeGreaterThanOrEqual(8);
      expect(second.top).toBe(first.top);
      const help = card.locator(".provider-help");
      const hint = (await help.locator("p").boundingBox())!;
      const link = (await help.getByRole("button").boundingBox())!;
      expect(link.y - second.bottom).toBeGreaterThanOrEqual(8);
      expect(link.x - (hint.x + hint.width)).toBeGreaterThanOrEqual(10);
      expect(await card.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
      if (width === 520) await card.screenshot({ path: info.outputPath(name + ".png") });
    }
  }
  await page.getByRole("button", { name: "Open billing" }).click();
  await page.locator("#edit-opencode-api").click();
  await expect(page.locator("#key-opencode-api")).toBeFocused();
  await expect(page.locator("#workspace-opencode-api")).toBeVisible();
  const calls = await page.evaluate(() => window.shell.calls);
  expect(calls.some(({ name, args }) => name === "open_link" && args.link === "zai-api")).toBe(true);
});

test("external provider drafts, validation and focus survive background updates", async ({ page }, info) => {
  await mockShell(page, {}, ["claude", "codex", "openrouter"]);
  await page.goto("/settings.html#providers");
  await expect(page.locator(".provider-head")).toHaveCount(11);
  await page.screenshot({ path: info.outputPath("providers.png") });
  await page.locator("#edit-openrouter").click();
  const key = page.locator("#key-openrouter");
  await expect(key).toBeFocused();
  await expect(page.locator("#save-openrouter")).toBeDisabled();
  await key.fill("test-input");
  await page.keyboard.press("ArrowLeft");
  await page.evaluate(() => window.shell.emit("view", window.shell.current.view));
  await expect(key).toBeFocused();
  await expect(key).toHaveValue("test-input");
  expect(await key.evaluate((input: HTMLInputElement) => input.selectionStart)).toBe(9);
  await page.evaluate(() => {
    window.shell.saveError = "Could not write settings";
    window.shell.emit("settings-changed");
  });
  await expect(page.getByRole("alert")).toHaveText("Could not write settings");
  await expect(key).toBeFocused();
  await expect(key).toHaveValue("test-input");
  await page.evaluate(() => { window.shell.failConnection = true; });
  await page.keyboard.press("Enter");
  await expect(page.getByText("Please check your connection", { exact: false })).toBeVisible();
  await expect(key).toHaveValue("test-input");
  await page.locator("#edit-openrouter").click();
  await page.locator("#edit-openrouter").click();
  await expect(key).toBeEmpty();
  await expect(page.locator("#save-openrouter")).toBeDisabled();
  await expect(page.locator("#key-qwen-api")).toHaveCount(0);
  await page.locator("#workspace-qwen-api").fill("billing");
  await page.locator("#workspace-opencode-api").fill("demo");
  await page.evaluate(() => window.shell.emit("view", window.shell.current.view));
  await expect(page.locator("#workspace-qwen-api")).toHaveValue("billing");
  await expect(page.locator("#workspace-opencode-api")).toHaveValue("demo");
});

test("tab navigation, shortcut recording and exclusive update actions", async ({ page }) => {
  await mockShell(page, { update: { version: "0.29.1", checking: true, installing: false, error: null } });
  await page.goto("/settings.html");
  await page.getByRole("tab", { name: "General" }).focus();
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("tab", { name: "Dashboard" })).toHaveAttribute("aria-selected", "true");
  await page.locator("#providers-at-once").selectOption("3");
  await page.getByRole("tab", { name: "Shortcuts" }).click();
  await page.locator(".recorder").click();
  await page.keyboard.press("Escape");
  await expect(page.locator(".recorder")).toHaveText("Ctrl+Alt+L");
  await page.getByRole("tab", { name: "Updates" }).click();
  await expect(page.getByText("Check Now")).toBeDisabled();
  await expect(page.getByText("Install and Relaunch")).toBeDisabled();
  const calls = await page.evaluate(() => window.shell.calls);
  expect(calls.filter(({ name }) => name === "suspend_hotkeys").map(({ args }) => args.suspended)).toEqual([true, false]);
  expect(calls.filter(({ name }) => name === "remember_settings_tab").map(({ args }) => args.tab)).toEqual(["dashboard", "shortcuts", "updates"]);
  expect(calls.some(({ name, args }) => name === "set_providers_at_once" && args.count === 3)).toBe(true);
});
