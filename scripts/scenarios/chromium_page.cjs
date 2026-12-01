// Opens a page in headless Chromium in real time, waits until it sets `window.RESULT`, and prints
// `{"result": …, "errors": […]}` as JSON (errors: uncaught exceptions and console errors of the page). With a
// screenshot path, it also takes a picture of the whole page once the result is there.
//
// Scenario scripts use it where Chromium's own `--dump-dom` with virtual time can't wait for media (a video seek
// never finishes under virtual time). puppeteer-core is installed into the shared build folder, never the repo:
//
//   node chromium_page.cjs <node_modules> <chromium> <page URL> <width> <height> [screenshot.png]

const path = require("path");

const [modules, executable, page, width, height, screenshot] = process.argv.slice(2);
const puppeteer = require(path.join(modules, "puppeteer-core"));
// How long a page may take to set its result.
const RESULT_TIMEOUT_MS = 180000;

async function main() {
  const browser = await puppeteer.launch({
    executablePath: executable,
    headless: true,
    args: [
      "--allow-file-access-from-files",
      "--autoplay-policy=no-user-gesture-required",
      "--hide-scrollbars",
      "--disable-gpu",
      "--force-device-scale-factor=1",
    ],
    defaultViewport: { width: Number(width), height: Number(height), deviceScaleFactor: 1 },
  });
  try {
    const tab = await browser.newPage();
    const errors = [];
    tab.on("pageerror", (error) => errors.push(String(error)));
    tab.on("console", (message) => {
      if (message.type() === "error") {
        errors.push(message.text());
      }
    });
    await tab.goto(page);
    await tab.waitForFunction("window.RESULT !== undefined", { timeout: RESULT_TIMEOUT_MS, polling: 100 });
    const result = await tab.evaluate(() => window.RESULT);
    if (screenshot) {
      await tab.screenshot({ path: screenshot, fullPage: true });
    }
    process.stdout.write(JSON.stringify({ result, errors }));
  } finally {
    await browser.close();
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
