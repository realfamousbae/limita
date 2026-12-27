import { expect, test } from "@playwright/test";
import { mockShell } from "./shell";

const winter = { holiday: { inSeason: true, enabled: true } };

/** Counts the pixels the snow has painted. */
const painted = () => {
  const canvas = document.querySelector<HTMLCanvasElement>("canvas.snow")!;
  const { data } = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height);
  return data.filter((value, index) => index % 4 === 3 && value > 0).length;
};

test("the snowflake button turns the winter look off and on", async ({ page }, info) => {
  await mockShell(page, winter, ["claude", "codex"]);
  await page.goto("/");
  const button = page.locator("#holiday");
  await expect(button).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".dashboard > canvas.snow")).toHaveCount(1);
  expect(await page.evaluate(painted)).toBeGreaterThan(100);
  await page.locator(".dashboard").screenshot({ path: info.outputPath("snow.png") });
  const snowy = (await page.locator(".dashboard").boundingBox())!;
  // The lying snow is outside, right on the top edge, and the window has room for it.
  const ledge = (await page.locator("canvas.snow-ledge").boundingBox())!;
  expect(ledge.y).toBe(0);
  expect(ledge.y + ledge.height).toBe(snowy.y);
  expect(await page.evaluate(() => {
    const canvas = document.querySelector<HTMLCanvasElement>("canvas.snow-ledge")!;
    return canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height).data.some((value) => value > 0);
  })).toBe(true);
  const reported = await page.evaluate(() => window.shell.calls.filter(({ name }) => name === "panel_resized").at(-1)!.args.height);
  expect(reported).toBe(snowy.height + ledge.height);
  await page.screenshot({ path: info.outputPath("ledge.png") });
  await button.click();
  await expect(page.locator("canvas.snow, canvas.snow-ledge")).toHaveCount(0);
  await expect(button).toHaveAttribute("aria-pressed", "false");
  await expect(button).toBeFocused();
  expect(await page.locator(".dashboard").boundingBox()).toEqual(snowy);
  await page.keyboard.press("Enter");
  await expect(page.locator("canvas.snow")).toHaveCount(1);
});

test("snow falls only while the dashboard is open and motion is welcome", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await mockShell(page, winter, ["claude"]);
  await page.goto("/");
  await expect(page.locator("canvas.snow")).toHaveCount(1);
  const picture = () => page.evaluate(() => document.querySelector<HTMLCanvasElement>("canvas.snow")!.toDataURL());
  const first = await picture();
  await expect.poll(picture).not.toBe(first);
  await page.evaluate(() => window.shell.emit("view", window.shell.current.view));
  await expect(page.locator("canvas.snow")).toHaveCount(1);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.waitForTimeout(100);
  const still = await picture();
  await page.waitForTimeout(200);
  expect(await picture()).toBe(still);
});

test("the pill wears a cap without growing", async ({ page }, info) => {
  await mockShell(page, { ...winter, mode: "pill" }, ["claude", "codex"]);
  await page.goto("/");
  const pill = page.locator(".pill");
  await expect(pill.locator("canvas.snow")).toHaveCount(1);
  expect(await page.evaluate(painted)).toBeGreaterThan(100);
  expect((await pill.boundingBox())!.height).toBe(34);
  await pill.screenshot({ path: info.outputPath("pill.png") });
});

test("out of season there is neither snow nor its switches", async ({ page }) => {
  await mockShell(page, {}, ["claude"]);
  await page.goto("/");
  await expect(page.locator("#settings")).toBeVisible();
  await expect(page.locator("#holiday, canvas.snow, canvas.snow-ledge")).toHaveCount(0);
  await page.goto("/settings.html#general");
  await expect(page.getByText("Floating window", { exact: true })).toBeVisible();
  await expect(page.getByText("Holiday look")).toHaveCount(0);
});

test("Settings has the same switch", async ({ page }) => {
  await mockShell(page, winter, ["claude"]);
  await page.goto("/settings.html#general");
  const toggle = page.getByRole("checkbox", { name: /Holiday look/ });
  await expect(toggle).toBeChecked();
  await toggle.click();
  await expect(toggle).not.toBeChecked();
  const calls = await page.evaluate(() => window.shell.calls.filter(({ name }) => name === "set_holiday_decor"));
  expect(calls.map(({ args }) => args.enabled)).toEqual([false]);
});
