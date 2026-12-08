// BIG-IP report-generator browser contract for the GitHub Pages deployment.
// SPDX-License-Identifier: AGPL-3.0-or-later

import { createServer } from "node:http";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import {
  basename,
  dirname,
  extname,
  join,
  normalize,
  resolve,
} from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const site = resolve(
  process.argv[2] ?? join(here, "..", "..", "..", "..", "site"),
);
const fixture = resolve(
  process.argv[3] ??
    join(here, "..", "..", "..", "tcl-bigip", "tests", "fixtures", "bigip.conf"),
);
const types = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json",
  ".wasm": "application/wasm",
};

function serve() {
  const server = createServer((request, response) => {
    const url = new URL(request.url ?? "/", "http://localhost");
    const relative = normalize(decodeURIComponent(url.pathname)).replace(
      /^(?:\.\.[/\\])+/,
      "",
    );
    const path = join(
      site,
      relative === "/" ? "index.html" : relative.replace(/\/$/, "/index.html"),
    );
    if (!path.startsWith(site)) return response.writeHead(403).end("no");
    readFile(path).then(
      (body) => {
        response.writeHead(200, {
          "content-type": types[extname(path)] ?? "application/octet-stream",
        });
        response.end(body);
      },
      () => response.writeHead(404).end("not found"),
    );
  });
  return new Promise((resolveServer) =>
    server.listen(0, "127.0.0.1", () => resolveServer(server)),
  );
}

let chromium;
try {
  ({ chromium } = createRequire(import.meta.url)("playwright"));
} catch {
  console.log(
    "playwright not installed — skipping BIG-IP report Pages boot check",
  );
  process.exit(0);
}

const server = await serve();
const { port } = server.address();
const browser = await chromium.launch({
  executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
});
const context = await browser.newContext({ acceptDownloads: true });
const page = await context.newPage();
const problems = [];
page.on("pageerror", (error) => problems.push(`page error: ${error.message}`));
page.on("console", (message) => {
  if (message.type() === "error")
    problems.push(`console error: ${message.text()}`);
});
page.on("requestfailed", (request) =>
  problems.push(
    `request failed: ${request.url()} (${request.failure()?.errorText ?? "?"})`,
  ),
);

try {
  await page.goto(
    `http://127.0.0.1:${port}/bigip-report-generator/?pages-test=1`,
    {
      waitUntil: "load",
    },
  );
  await page.waitForFunction(
    () => document.querySelector("#status")?.classList.contains("ok"),
    undefined,
    { timeout: 120_000 },
  );
  const version = (await page.textContent("#ver"))?.trim();
  if (!version || !version.startsWith("engine v"))
    throw new Error("the report WASM engine did not expose its version");

  const source =
    "#TMSH-VERSION: 21.1.0.1\n" + (await readFile(fixture, "utf8")).trimEnd();
  const regexLine = "        set found [regexp {before[} input]";
  const regexRule = [
    "gtm rule /Common/report_regex {",
    "    when DNS_REQUEST {",
    regexLine,
    "        DNS::scrape",
    "    }",
    "}",
  ];
  const searchLine =
    "        set found [lsearch -exact [class names /Common/report_hosts] [HTTP::host]]";
  const searchRule = [
    "ltm rule /Common/report_search {",
    "    when HTTP_REQUEST {",
    searchLine,
    "    }",
    "}",
  ];
  const searchGroup = [
    "ltm data-group internal /Common/report_hosts {",
    "    type string",
    "    records { www.example.com { } }",
    "}",
  ];
  const filename = basename(fixture);
  const line = source.split(/\r\n|\r|\n/).length + 3;
  const column = regexLine.indexOf("[}") + 1;
  const searchLocation = `${filename}:${line + regexRule.length}:${searchLine.indexOf("class names") + 1}`;
  await page.setInputFiles("#picker", {
    name: filename,
    mimeType: "text/plain",
    buffer: Buffer.from([source, ...regexRule, ...searchRule, ...searchGroup, ""].join("\n")),
  });
  await page.setInputFiles("#vexRules", {
    name: "advisories.json",
    mimeType: "application/json",
    buffer: Buffer.from(JSON.stringify([{
      id: "CVE-2099-0001",
      advisory: "https://example.com/advisory",
      affected: [{ min: "16.1.0", before: "16.1.4" }],
      requires: [{ kind: "module_provisioned", module: "ltm" }],
    }])),
  });
  await page.waitForFunction(
    () =>
      !(document.querySelector("#go") instanceof HTMLButtonElement) ||
      !document.querySelector("#go").disabled,
    undefined,
    { timeout: 30_000 },
  );
  const downloadPromise = page.waitForEvent("download", { timeout: 120_000 });
  await page.click("#go");
  const download = await downloadPromise;
  await page.waitForFunction(
    () =>
      document.querySelector("#status")?.textContent?.startsWith("done —") &&
      document.querySelector("#result")?.classList.contains("show"),
    undefined,
    { timeout: 120_000 },
  );
  if (!download.suggestedFilename().endsWith(".html"))
    throw new Error(`unexpected report filename: ${download.suggestedFilename()}`);
  const reportPath = await download.path();
  if (!reportPath) throw new Error("generated report download has no local path");
  const report = await readFile(reportPath, "utf8");
  if (!report.includes("www_vs"))
    throw new Error("generated report does not contain the fixture's virtual server");
  const diagnostic = await page.evaluate((html) => {
    const doc = new DOMParser().parseFromString(html, "text/html");
    const row = [...doc.querySelectorAll(".config-diag")].find(
      (element) =>
        element.querySelector(".diag-code")?.textContent === "E208" &&
        element.querySelector(".diag-rule")?.textContent === "/Common/report_regex",
    );
    const link = row?.querySelector(".diag-rule");
    const anchor = link?.getAttribute("href")?.slice(1);
    const advisory = [...doc.querySelectorAll(".config-diag")].find(
      (element) =>
        element.querySelector(".diag-code")?.textContent === "IRULE2005" &&
        element.querySelector(".diag-rule")?.textContent ===
          "/Common/report_regex",
    );
    const search = [...doc.querySelectorAll(".config-diag")].find(
      (element) =>
        element.querySelector(".diag-code")?.textContent === "BIGIP6045" &&
        element.querySelector(".diag-rule")?.textContent === "/Common/report_search",
    );
    const searchAnchor = search
      ?.querySelector(".diag-rule")
      ?.getAttribute("href")
      ?.slice(1);
    return {
      searchSeverity: search?.querySelector(".diag-severity")?.textContent,
      searchLocation: search?.querySelector(".diag-location")?.textContent,
      hasSearchTarget: !!searchAnchor && !!doc.getElementById(searchAnchor),
      severity: row?.querySelector(".diag-severity")?.textContent,
      location: row?.querySelector(".diag-location")?.textContent,
      hasTarget: !!anchor && !!doc.getElementById(anchor),
      advisorySeverity: advisory?.querySelector(".diag-severity")?.textContent,
      advisoryMessage: advisory?.querySelector(".diag-message")?.textContent,
      advisoryLink: advisory
        ?.querySelector('a[target="_blank"]')
        ?.getAttribute("href"),
    };
  }, report);
  assert.equal(diagnostic.searchSeverity, "hint");
  assert.ok(
    diagnostic.searchLocation?.endsWith(searchLocation),
    diagnostic.searchLocation,
  );
  assert.ok(diagnostic.hasSearchTarget);
  if (
    diagnostic.severity !== "error" ||
    !diagnostic.location?.endsWith(`${filename}:${line}:${column}`) ||
    !diagnostic.hasTarget
  ) {
    throw new Error(
      `incorrect positioned GTM diagnostic: ${JSON.stringify(diagnostic)}`,
    );
  }
  if (
    diagnostic.advisorySeverity !== "warning" ||
    !diagnostic.advisoryMessage?.includes("CVE-2026-120722") ||
    !diagnostic.advisoryMessage?.includes("21.1.0.1") ||
    diagnostic.advisoryLink !== "https://my.f5.com/manage/s/article/K000163945"
  ) {
    throw new Error(`incorrect GTM advisory: ${JSON.stringify(diagnostic)}`);
  }

  const edited = await context.newPage();
  edited.on("pageerror", (error) => problems.push(`report page error: ${error.message}`));
  await edited.setContent(report);
  await edited.getByRole("button", { name: /^Security/ }).click();
  await edited.getByRole("button", { name: "Review CVE-2099-0001" }).waitFor();
  await edited.getByRole("button", { name: "Add statement" }).click();
  await edited.getByLabel("CVE ID").fill("CVE-2099-0002");
  await edited.getByLabel("State", { exact: true }).selectOption("not_affected");
  await edited.getByLabel("Justification").selectOption("requires_configuration");
  const rationale = "Fixture evidence with </script> and /Common/example.";
  await edited.getByLabel("Evidence or rationale").fill(rationale);
  await edited.getByRole("button", { name: "Save statement" }).click();
  await edited.getByRole("button", { name: "Edit CVE-2099-0002" }).waitFor();

  const vexPromise = edited.waitForEvent("download");
  await edited.getByRole("button", { name: "Export report VEX" }).click();
  const vexPath = await (await vexPromise).path();
  const vex = JSON.parse(await readFile(vexPath, "utf8"));
  const statement = vex.vulnerabilities.find((finding) => finding.id === "CVE-2099-0002");
  assert.equal(vex.specVersion, "1.6");
  assert.equal(statement.affects[0].ref, vex.components[0]["bom-ref"]);
  assert.equal(statement.analysis.detail, rationale);

  const revisedPromise = edited.waitForEvent("download");
  await edited.getByRole("button", { name: "Download updated report" }).click();
  const revisedPath = await (await revisedPromise).path();
  const reopened = await context.newPage();
  reopened.on("pageerror", (error) => problems.push(`reopened report error: ${error.message}`));
  await reopened.setContent(await readFile(revisedPath, "utf8"));
  await reopened.getByRole("button", { name: /^Security/ }).click();
  await reopened.getByRole("button", { name: "Edit CVE-2099-0002" }).click();
  assert.equal(await reopened.getByLabel("Evidence or rationale").inputValue(), rationale);
  await reopened.close();
  await edited.close();

  if (problems.length > 0) throw new Error(problems.join("\n"));
  console.log(
    `BIG-IP report generator generated ${download.suggestedFilename()} from a config fixture (${version})`,
  );
} catch (error) {
  if (problems.length > 0) console.error(problems.join("\n"));
  throw error;
} finally {
  await context.close();
  await browser.close();
  await new Promise((done) => server.close(done));
}
