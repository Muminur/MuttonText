// Checks what an element looks like without comparing it with a picture
import type { Locator, Page } from "@playwright/test";
import { expect } from "./test";

/** The default and the smallest size of the window are those of tauri.conf.json. */
export const SIZES = {
  large: { width: 1280, height: 800 },
  default: { width: 900, height: 680 },
  smallest: { width: 640, height: 480 },
};
export const THEMES = ["light", "dark"] as const;

/**
 * Finds what was forgotten for one of the themes: text and icons that have nearly the
 * color of what is behind them, and light areas in the dark theme.
 */
export const themeProblems = (locator: Locator) =>
  locator.evaluate((root) => {
    type Color = [number, number, number, number];
    const parse = (color: string): Color => {
      const [r, g, b, a = 1] = (color.match(/[\d.]+/g) ?? []).map(Number);
      return [r, g, b, a];
    };
    const over = (top: Color, below: Color): Color => {
      const mix = (i: number) => top[i] * top[3] + below[i] * (1 - top[3]);
      return [mix(0), mix(1), mix(2), 1];
    };
    const background = (element: Element | null): Color => {
      if (!element) return [255, 255, 255, 1];
      const own = parse(getComputedStyle(element).backgroundColor);
      return own[3] === 1 ? own : over(own, background(element.parentElement));
    };
    const luminance = (color: Color) => {
      const [r, g, b] = color.slice(0, 3).map((value) => {
        const part = value / 255;
        return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };

    const isDark = document.documentElement.classList.contains("dark");
    const problems: string[] = [];
    for (const element of [root, ...root.querySelectorAll("*")]) {
      if (!element.checkVisibility()) continue;
      if (element.getBoundingClientRect().width <= 1) continue; // only for screen readers
      const style = getComputedStyle(element);
      const behind = background(element);
      const hasText = [...element.childNodes].some(
        (node) => node.nodeType === Node.TEXT_NODE && node.textContent?.trim(),
      );
      const what = `<${element.tagName.toLowerCase()}> “${element.textContent?.slice(0, 40)}”`;
      if (hasText || element.tagName === "svg") {
        const color = parse(style.color);
        // The text of the snippet is transparent; the layer behind it shows the text.
        if (color[3] > 0) {
          const [one, other] = [luminance(over(color, behind)), luminance(behind)];
          const contrast = (Math.max(one, other) + 0.05) / (Math.min(one, other) + 0.05);
          if (contrast < 2) problems.push(`${what} has a contrast of ${contrast.toFixed(1)}`);
        }
      }
      if (isDark && parse(style.backgroundColor)[3] > 0 && luminance(behind) > 0.4) {
        problems.push(`${what} is light: ${style.backgroundColor}`);
      }
    }
    return problems;
  });

/** Finds what is too wide: parts that scroll to the side, and text that is outside. */
const widthProblems = (locator: Locator) =>
  locator.evaluate((root) => {
    const { left, right } = root.getBoundingClientRect();
    const problems: string[] = [];
    for (const element of [root, ...root.querySelectorAll("*")]) {
      const { overflowX, textOverflow } = getComputedStyle(element);
      if (/auto|scroll/.test(overflowX) && element.scrollWidth > element.clientWidth) {
        problems.push(`<${element.tagName.toLowerCase()} class="${element.className}"> scrolls`);
      }
      if (textOverflow === "ellipsis" || element.clientWidth === 1) continue;
      for (const node of element.childNodes) {
        if (node.nodeType !== Node.TEXT_NODE) continue;
        const range = document.createRange();
        range.selectNode(node);
        const box = range.getBoundingClientRect();
        if (box.width > 0 && (box.left < left || box.right > right)) {
          problems.push(`“${node.textContent?.slice(0, 40)}” is outside`);
        }
      }
    }
    return problems;
  });

/** The window itself must not scroll, whatever is shown in it. */
export async function expectNoPageScrollbar(page: Page): Promise<void> {
  const { width, height } = await page.evaluate(() => ({
    width: document.documentElement.scrollWidth,
    height: document.documentElement.scrollHeight,
  }));
  expect({ width, height }).toEqual(page.viewportSize());
}

/** Something that is open on top of the window is completely visible and legible. */
export async function expectToFit(popup: Locator): Promise<void> {
  await expect(popup).toBeInViewport({ ratio: 1 });
  expect(await widthProblems(popup), "too wide").toEqual([]);
  // Some colors change slowly.
  await expect.poll(() => themeProblems(popup), "problems with the theme").toEqual([]);
  await expectNoPageScrollbar(popup.page());
}
