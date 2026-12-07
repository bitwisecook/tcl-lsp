// SPDX-License-Identifier: AGPL-3.0-or-later
// Generated from rust/bigip-report-gen/frontend/src — DO NOT EDIT; edit the .ts source.
"use strict";
(() => {
  // src/vex/model.ts
  var STATES = {
    in_triage: "In triage",
    exploitable: "Exploitable",
    not_affected: "Not affected",
    resolved: "Resolved",
    false_positive: "False positive"
  };
  var JUSTIFICATIONS = {
    code_not_present: "Code not present",
    code_not_reachable: "Code not reachable",
    requires_configuration: "Requires configuration",
    requires_dependency: "Requires dependency",
    requires_environment: "Requires environment",
    protected_by_compiler: "Protected by compiler",
    protected_at_runtime: "Protected at runtime",
    protected_at_perimeter: "Protected at perimeter",
    protected_by_mitigating_control: "Protected by a mitigating control"
  };
  function record(value) {
    return value !== null && typeof value === "object" ? value : {};
  }
  function string(value) {
    return typeof value === "string" ? value.trim() : "";
  }
  function known(values, value) {
    return Object.prototype.hasOwnProperty.call(values, value);
  }
  function advisoryUrl(value) {
    const text = string(value);
    if (!text) return void 0;
    const url = new URL(text);
    if (url.protocol !== "https:" || url.username || url.password || text.length > 2048) {
      throw new Error("Enter an HTTPS advisory URL.");
    }
    return url.href;
  }
  function readStatement(value, origin) {
    const raw = record(value);
    const input = record(raw.analysis);
    const id = string(raw.id).toUpperCase();
    if (!/^CVE-\d{4}-\d{4,31}$/.test(id)) throw new Error("Enter a valid CVE ID.");
    const state = string(input.state);
    if (!known(STATES, state)) throw new Error(`${id} has an unsupported VEX state.`);
    const detail = string(input.detail);
    if (!detail || detail.length > 1e4)
      throw new Error(`${id} needs evidence or rationale of up to 10,000 characters.`);
    const justification = string(input.justification);
    if ((justification || state === "not_affected") && !known(JUSTIFICATIONS, justification)) {
      throw new Error(`${id} needs a CycloneDX justification for this assessment.`);
    }
    const timestamp = string(input.lastUpdated);
    const lastUpdated = timestamp && Number.isFinite(Date.parse(timestamp)) ? new Date(timestamp).toISOString() : void 0;
    return {
      id,
      origin,
      advisory: advisoryUrl(raw.advisory),
      analysis: {
        state,
        detail,
        justification: known(JUSTIFICATIONS, justification) ? justification : void 0,
        lastUpdated
      }
    };
  }
  function effectiveStatements(device) {
    const combined = new Map([...device.generated, ...device.reviews]);
    return [...combined.values()].sort((a, b) => a.id.localeCompare(b.id));
  }
  function readImport(document2) {
    const doc = record(document2);
    if (doc.bomFormat !== "CycloneDX" || !["1.4", "1.5", "1.6", "1.7"].includes(string(doc.specVersion)) || !Array.isArray(doc.components) || !Array.isArray(doc.vulnerabilities)) {
      throw new Error("Choose a CycloneDX JSON document with components and VEX statements.");
    }
    const components = doc.components.map((value) => {
      const entry = record(value);
      const ref = string(entry["bom-ref"]);
      const version = string(entry.version);
      const properties = Array.isArray(entry.properties) ? entry.properties.map(record) : [];
      const snapshot = properties.find((p) => p.name === "tcl-lsp:bigip:snapshot");
      const name = string(snapshot?.value) || string(entry.name) || ref;
      return { ref, version, label: [name, version, ref].filter(Boolean).join(" \xB7 ") };
    }).filter((entry) => entry.ref);
    if (!components.length || new Set(components.map((c) => c.ref)).size !== components.length) {
      throw new Error("The file needs components with distinct CycloneDX references.");
    }
    return { components, vulnerabilities: doc.vulnerabilities };
  }
  function normalVersion(version) {
    return version.replace(/^(\d+\.\d+\.\d+)\.0$/, "$1");
  }
  function statementsForComponent(document2, reference, device) {
    const component = document2.components.find((c) => c.ref === reference);
    if (!component) throw new Error("Select a source component.");
    if (device.version && component.version && normalVersion(device.version) !== normalVersion(component.version)) {
      throw new Error(
        `Source TMOS ${component.version} differs from this device\u2019s TMOS ${device.version}.`
      );
    }
    const statements = /* @__PURE__ */ new Map();
    for (const entry of document2.vulnerabilities) {
      const vulnerability = record(entry);
      const targets = Array.isArray(vulnerability.affects) ? vulnerability.affects.map(record) : [];
      const target = targets.find((affect) => affect.ref === reference);
      if (!target) continue;
      if (target.versions !== void 0 && (!Array.isArray(target.versions) || target.versions.length)) {
        throw new Error(
          "This component has version-scoped statements. Add the assessed statements manually."
        );
      }
      const advisories = Array.isArray(vulnerability.advisories) ? vulnerability.advisories.map(record) : [];
      const advisory = advisories.find((entry2) => string(entry2.url).startsWith("https://"))?.url;
      const statement = readStatement({ ...vulnerability, advisory }, "imported");
      if (statements.has(statement.id) || device.reviews.has(statement.id)) {
        throw new Error(
          `${statement.id} already has a statement. Edit or remove it before importing.`
        );
      }
      statements.set(statement.id, statement);
    }
    if (!statements.size) throw new Error("The selected component has no VEX statements to import.");
    return [...statements.values()];
  }
  function cyclonedxDocument(devices) {
    const serial = globalThis.crypto?.randomUUID?.();
    return {
      $schema: "http://cyclonedx.org/schema/bom-1.6.schema.json",
      bomFormat: "CycloneDX",
      specVersion: "1.6",
      version: 1,
      ...serial ? { serialNumber: "urn:uuid:" + serial } : {},
      components: devices.map((device, i) => ({
        type: "firmware",
        "bom-ref": `bigip-${i + 1}`,
        group: "F5",
        name: "BIG-IP",
        version: device.version || void 0,
        properties: [
          { name: "tcl-lsp:bigip:snapshot", value: device.source || device.name },
          { name: "tcl-lsp:bigip:device", value: device.name }
        ]
      })),
      vulnerabilities: devices.flatMap(
        (device, i) => effectiveStatements(device).map((statement) => {
          const ref = `bigip-${i + 1}`;
          const generated = device.generated.get(statement.id);
          const properties = [
            { name: "tcl-lsp:bigip:vex:origin", value: statement.origin }
          ];
          if (generated && statement !== generated) {
            properties.push(
              { name: "tcl-lsp:bigip:vex:generated-state", value: generated.analysis.state },
              { name: "tcl-lsp:bigip:vex:generated-detail", value: generated.analysis.detail }
            );
          }
          return {
            "bom-ref": `${ref}-${statement.id}`,
            id: statement.id,
            advisories: statement.advisory ? [{ url: statement.advisory }] : void 0,
            analysis: statement.analysis,
            affects: [{ ref }],
            properties
          };
        })
      )
    };
  }

  // src/vex/editor.ts
  function element(root, selector) {
    const node = root.querySelector(selector);
    if (!node) throw new Error(`Missing report VEX control ${selector}`);
    return node;
  }
  function optionList(select, labels) {
    for (const [value, label] of Object.entries(labels)) {
      select.add(new Option(label, value));
    }
  }
  function download(file, parts, type) {
    const url = URL.createObjectURL(new Blob(parts, { type }));
    const link = document.createElement("a");
    link.href = url;
    link.download = file;
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1e3);
  }
  function readDevice(section) {
    const device = {
      name: section.dataset.vexName || "BIG-IP device",
      version: section.dataset.vexVersion || "",
      source: (section.dataset.vexSource || "").split(/[/\\]/).pop() || "",
      generated: /* @__PURE__ */ new Map(),
      reviews: /* @__PURE__ */ new Map()
    };
    for (const row of section.querySelectorAll("tr[data-vex-id]")) {
      const statement = readStatement(
        {
          id: row.dataset.vexId,
          advisory: row.querySelector("a")?.getAttribute("href"),
          analysis: {
            state: row.dataset.vexState,
            justification: row.dataset.vexJustification,
            detail: row.querySelector("[data-vex-detail]")?.textContent
          }
        },
        "automated"
      );
      device.generated.set(statement.id, statement);
    }
    return device;
  }
  function readSaved(payload, devices) {
    const records = JSON.parse(payload);
    if (!Array.isArray(records)) throw new Error("Invalid embedded VEX statements.");
    const reviewed = devices.map(() => /* @__PURE__ */ new Map());
    for (const { device, statement } of records) {
      if (!Number.isInteger(device) || !reviewed[device] || !statement || !["manual", "imported"].includes(statement.origin)) {
        throw new Error("Invalid device or source in the embedded VEX statements.");
      }
      const parsed = readStatement(statement, statement.origin);
      if (reviewed[device].has(parsed.id))
        throw new Error(`Duplicate embedded statement ${parsed.id}.`);
      reviewed[device].set(parsed.id, parsed);
    }
    devices.forEach((device, i) => {
      device.reviews = reviewed[i];
    });
  }
  function renderRows(rows, device, edit, remove) {
    rows.replaceChildren();
    for (const statement of effectiveStatements(device)) {
      const { id, advisory, analysis, origin } = statement;
      const row = rows.insertRow();
      row.className = "searchable";
      row.dataset.searchType = "vex";
      row.dataset.search = `${id} ${STATES[analysis.state]} ${analysis.detail} ${origin}`;
      const idCell = row.insertCell();
      idCell.className = "mono small";
      if (advisory) {
        const link = document.createElement("a");
        link.href = advisory;
        link.rel = "noopener noreferrer";
        link.target = "_blank";
        link.textContent = id;
        idCell.append(link);
      } else {
        idCell.textContent = id;
      }
      const badge = document.createElement("span");
      const colour = analysis.state === "exploitable" ? "red" : ["not_affected", "resolved", "false_positive"].includes(analysis.state) ? "green" : "amber";
      badge.className = `tag ${colour}`;
      badge.textContent = STATES[analysis.state];
      row.insertCell().append(badge);
      const evidence = row.insertCell();
      evidence.className = "small vex-evidence";
      evidence.textContent = analysis.detail;
      if (analysis.justification) {
        const justification = document.createElement("div");
        justification.className = "muted";
        justification.textContent = JUSTIFICATIONS[analysis.justification];
        evidence.append(justification);
      }
      const generated = device.generated.get(id);
      if (origin !== "automated" && generated) {
        const baseline = document.createElement("details");
        const title = document.createElement("summary");
        title.textContent = `Automated finding \xB7 ${STATES[generated.analysis.state]}`;
        const note = document.createElement("div");
        note.textContent = generated.analysis.detail;
        baseline.append(title, note);
        evidence.append(baseline);
      }
      const source = row.insertCell();
      source.className = "small";
      source.textContent = origin === "automated" ? "Automated" : origin === "manual" ? "Manual" : "Imported";
      if (analysis.lastUpdated) {
        const time = document.createElement("time");
        time.dateTime = analysis.lastUpdated;
        time.textContent = analysis.lastUpdated.slice(0, 10);
        source.append(document.createElement("br"), time);
      }
      const actions = row.insertCell();
      actions.className = "vex-row-actions";
      const editButton = document.createElement("button");
      editButton.type = "button";
      editButton.textContent = origin === "automated" ? "Review" : "Edit";
      editButton.setAttribute("aria-label", `${editButton.textContent} ${id}`);
      editButton.addEventListener("click", () => edit(statement));
      actions.append(editButton);
      if (origin !== "automated") {
        const removeButton = document.createElement("button");
        removeButton.type = "button";
        removeButton.textContent = generated ? "Restore automated" : "Remove";
        removeButton.setAttribute("aria-label", `${removeButton.textContent} ${id}`);
        removeButton.addEventListener("click", () => remove(statement));
        actions.append(removeButton);
      }
    }
    if (!rows.rows.length) {
      const cell = rows.insertRow().insertCell();
      cell.colSpan = 5;
      cell.className = "small muted";
      cell.textContent = "No VEX statements for this device.";
    }
  }
  function deviceEditor(section, device, changed) {
    const rows = element(section, "[data-vex-rows]");
    const add = element(section, "[data-vex-add]");
    const form = element(section, "[data-vex-form]");
    const status = element(section, "[data-vex-status]");
    const cve = element(form, "[name=cve]");
    const state = element(form, "[name=state]");
    const justificationLabel = element(form, "[data-vex-justification]");
    const justification = element(form, "[name=justification]");
    const advisory = element(form, "[name=advisory]");
    const detail = element(form, "[name=detail]");
    const importForm = element(section, "[data-vex-import-form]");
    const component = element(importForm, "[name=component]");
    const importSummary = element(importForm, "[data-vex-import-summary]");
    const file = element(section, "[data-vex-file]");
    const importButton = element(section, "[data-vex-import]");
    let editingId;
    let candidate;
    let opener = add;
    optionList(state, STATES);
    justification.add(new Option("Select a justification", ""));
    optionList(justification, JUSTIFICATIONS);
    function notify(message, error = false) {
      status.textContent = message;
      status.classList.toggle("vex-error", error);
    }
    function updateJustification() {
      justificationLabel.hidden = state.value !== "not_affected";
      justification.required = !justificationLabel.hidden;
    }
    function open(statement) {
      opener = document.activeElement instanceof HTMLElement ? document.activeElement : add;
      editingId = statement?.id;
      form.reset();
      importForm.hidden = true;
      cve.value = statement?.id || "";
      cve.readOnly = editingId !== void 0;
      state.value = statement?.analysis.state || "in_triage";
      justification.value = statement?.analysis.justification || "";
      advisory.value = statement?.advisory || "";
      detail.value = statement?.analysis.detail || "";
      const verb = statement?.origin === "automated" ? "Review" : "Edit";
      element(form, "[data-vex-form-title]").textContent = statement ? `${verb} ${statement.id}` : "Add statement";
      updateJustification();
      form.hidden = false;
      (statement ? state : cve).focus();
    }
    function draw(refreshSearch = true) {
      renderRows(rows, device, open, (statement) => {
        if (editingId === statement.id) form.hidden = true;
        device.reviews.delete(statement.id);
        changed();
        draw();
        add.focus();
        notify(
          `${statement.id} ${device.generated.has(statement.id) ? "restored to the automated finding" : "removed"}. Download the updated report to keep this change.`
        );
      });
      if (refreshSearch) document.dispatchEvent(new Event("f5-vex-changed"));
    }
    add.addEventListener("click", () => open());
    state.addEventListener("change", updateJustification);
    element(form, "[data-vex-cancel]").addEventListener("click", () => {
      form.hidden = true;
      opener.focus();
    });
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      try {
        const statement = readStatement(
          {
            id: cve.value,
            advisory: advisory.value,
            analysis: {
              state: state.value,
              justification: justification.required ? justification.value : void 0,
              detail: detail.value,
              lastUpdated: (/* @__PURE__ */ new Date()).toISOString()
            }
          },
          "manual"
        );
        if (!editingId && (device.reviews.has(statement.id) || device.generated.has(statement.id))) {
          throw new Error(`${statement.id} is already listed. Use its Review or Edit action.`);
        }
        device.reviews.set(statement.id, statement);
        changed();
        draw();
        form.hidden = true;
        add.focus();
        notify(
          `${statement.id} saved for ${device.name}. Download the updated report to keep this change.`
        );
      } catch (error) {
        notify(error instanceof Error ? error.message : String(error), true);
      }
    });
    importButton.addEventListener("click", () => file.click());
    file.addEventListener("change", async () => {
      const input = file.files?.[0];
      if (!input) return;
      file.value = "";
      importButton.disabled = true;
      try {
        if (input.size > 8 * 1024 * 1024) throw new Error("Choose a VEX document smaller than 8 MB.");
        candidate = readImport(JSON.parse(await input.text()));
        component.replaceChildren(
          ...candidate.components.map((source) => new Option(source.label, source.ref))
        );
        importSummary.textContent = `Statements will be assigned to ${device.name}${device.version ? ` \xB7 TMOS ${device.version}` : ""}.`;
        notify(`Choose the source component from ${input.name}.`);
        form.hidden = true;
        importForm.hidden = false;
        component.focus();
      } catch (error) {
        notify(error instanceof Error ? error.message : String(error), true);
      } finally {
        importButton.disabled = false;
      }
    });
    element(importForm, "[data-vex-import-cancel]").addEventListener("click", () => {
      candidate = void 0;
      importForm.hidden = true;
      importButton.focus();
    });
    importForm.addEventListener("submit", (event) => {
      event.preventDefault();
      if (!candidate) return;
      try {
        const statements = statementsForComponent(candidate, component.value, device);
        for (const statement of statements) device.reviews.set(statement.id, statement);
        changed();
        draw();
        candidate = void 0;
        importForm.hidden = true;
        importButton.focus();
        notify(
          `Imported ${statements.length} ${statements.length === 1 ? "statement" : "statements"} for ${device.name}. Download the updated report to keep them.`
        );
      } catch (error) {
        notify(error instanceof Error ? error.message : String(error), true);
      }
    });
    draw(false);
  }
  function startVexEditor() {
    const sections = [...document.querySelectorAll("[data-vex]")];
    if (!sections.length) return;
    const ending = "</body></html>";
    const shell = document.documentElement.outerHTML;
    const original = shell.endsWith(ending) ? shell.slice(0, -ending.length) : void 0;
    document.addEventListener(
      "DOMContentLoaded",
      () => {
        const assets = element(document, "#f5-report-assets");
        const payload = element(assets, "#f5-vex-statements");
        const devices = sections.map(readDevice);
        let restoreError = "";
        try {
          readSaved(payload.textContent || "[]", devices);
        } catch (error) {
          restoreError = error instanceof Error ? error.message : String(error);
        }
        const saveButtons = sections.map(
          (section) => element(section, "[data-vex-save]")
        );
        let dirty = false;
        const change = () => {
          dirty = true;
          for (const button of saveButtons) button.disabled = original === void 0;
        };
        const warnUnsaved = (event) => {
          if (dirty) event.preventDefault();
        };
        window.addEventListener("beforeunload", warnUnsaved);
        sections.forEach((section, index) => {
          deviceEditor(section, devices[index], change);
          const status = element(section, "[data-vex-status]");
          if (restoreError) {
            status.textContent = `Could not load embedded VEX statements. ${restoreError}`;
            status.classList.add("vex-error");
          }
          element(section, "[data-vex-export]").addEventListener("click", () => {
            download(
              "bigip-vex.cdx.json",
              [JSON.stringify(cyclonedxDocument(devices), null, 2) + "\n"],
              "application/json"
            );
          });
          saveButtons[index].addEventListener("click", () => {
            if (original === void 0) return;
            const copy = assets.cloneNode(true);
            const reviews = devices.flatMap(
              (device, i) => [...device.reviews.values()].map((statement) => ({ device: i, statement }))
            );
            const safeJson = JSON.stringify(reviews).replace(/</g, "\\u003c").replace(/>/g, "\\u003e").replace(/&/g, "\\u0026");
            element(copy, "#f5-vex-statements").textContent = safeJson;
            download(
              "bigip-report-with-vex.html",
              ["<!DOCTYPE html>\n", original, copy.outerHTML, ending],
              "text/html"
            );
            dirty = false;
            for (const button of saveButtons) button.disabled = true;
            status.textContent = "Updated report downloaded with all current VEX statements.";
            status.classList.remove("vex-error");
          });
        });
        document.dispatchEvent(new Event("f5-vex-changed"));
      },
      { once: true }
    );
  }

  // src/pages/report.ts
  startVexEditor();
  (function() {
    "use strict";
    (function iosTapBridge() {
      var ACTIONABLE = ".tab,.dev-tab,.chip[data-target],.objlink,.ref-obj,[data-oid],[data-oref],tr.expandable";
      var sx = 0, sy = 0, moved = false, t0 = 0;
      document.addEventListener("touchstart", function(e) {
        if (e.touches.length !== 1) {
          moved = true;
          return;
        }
        moved = false;
        t0 = Date.now();
        sx = e.touches[0].clientX;
        sy = e.touches[0].clientY;
      }, { passive: true });
      document.addEventListener("touchmove", function(e) {
        var t = e.touches[0];
        if (!t) return;
        if (Math.abs(t.clientX - sx) > 10 || Math.abs(t.clientY - sy) > 10) moved = true;
      }, { passive: true });
      document.addEventListener("touchend", function(e) {
        if (moved || Date.now() - t0 > 700) return;
        var tgt = e.target;
        if (!tgt || typeof tgt.closest !== "function") return;
        if (tgt.closest("input,select,textarea,option,label,a[href]")) return;
        var el = tgt.closest(ACTIONABLE);
        if (!el) return;
        e.preventDefault();
        if (typeof el.click === "function") el.click();
      }, { passive: false });
    })();
    var root = document.documentElement;
    var order = ["auto", "light", "dark"];
    var THEME_ICON = { auto: "\u25D0", light: "\u2600", dark: "\u263E" };
    var THEME_LABEL = { auto: "Auto (match system)", light: "Light", dark: "Dark" };
    var toggle = document.getElementById("themeToggle");
    function reflectTheme(mode) {
      if (!toggle) return;
      toggle.textContent = THEME_ICON[mode] || THEME_ICON.auto;
      toggle.title = "Theme: " + (THEME_LABEL[mode] || mode) + " \u2014 click to change";
      toggle.setAttribute("aria-label", "Theme: " + (THEME_LABEL[mode] || mode));
    }
    var current = "auto";
    try {
      var saved = localStorage.getItem("f5report-theme");
      if (saved && order.indexOf(saved) !== -1) current = saved;
    } catch (e) {
    }
    root.setAttribute("data-theme", current);
    reflectTheme(current);
    if (toggle) {
      toggle.addEventListener("click", function() {
        current = order[(order.indexOf(current) + 1) % order.length];
        root.setAttribute("data-theme", current);
        try {
          localStorage.setItem("f5report-theme", current);
        } catch (e) {
        }
        reflectTheme(current);
      });
    }
    document.querySelectorAll(".dev-tab").forEach(function(btn) {
      btn.addEventListener("click", function() {
        var id = btn.dataset.dev;
        document.querySelectorAll(".dev-tab").forEach(function(b) {
          b.classList.toggle("active", b === btn);
        });
        document.querySelectorAll(".device").forEach(function(d) {
          d.classList.toggle("active", d.dataset.dev === id);
        });
      });
    });
    document.querySelectorAll(".device").forEach(function(device) {
      device.querySelectorAll(".tab").forEach(function(tab) {
        function activate() {
          var name = tab.dataset.panel;
          device.querySelectorAll(".tab").forEach(function(t) {
            t.classList.toggle("active", t === tab);
          });
          device.querySelectorAll(".panel").forEach(function(p) {
            p.classList.toggle("active", p.dataset.panel === name);
          });
          tab.scrollIntoView({ inline: "center", block: "nearest" });
          var strip = device.querySelector(".tabs");
          if (strip && strip.getBoundingClientRect().top < 0) {
            strip.scrollIntoView({ block: "start", behavior: "smooth" });
          }
        }
        tab.addEventListener("click", activate);
      });
    });
    document.querySelectorAll(".device").forEach(function(device) {
      var sel = device.querySelector(".partition-filter");
      if (!sel) return;
      function rowPartition(row) {
        var ds = row.getAttribute("data-search") || "";
        var m = ds.match(/(?:^|\s)\/([^/\s]+)\//);
        return m ? m[1] : null;
      }
      function apply() {
        var val = sel.value;
        device.querySelectorAll(".grid tbody tr.searchable").forEach(function(row) {
          var part = rowPartition(row);
          var show = val === "__all__" || part === null || part === val || part === "Common";
          row.classList.toggle("part-hidden", !show);
          var det = row.nextElementSibling;
          if (det && det.classList.contains("detail")) {
            det.classList.toggle("part-hidden", !show);
          }
        });
      }
      sel.addEventListener("change", apply);
    });
    (function brandHome() {
      var homes = document.querySelectorAll(".brand-home");
      if (!homes.length) return;
      var openDevice = document.querySelector(".dev-tab.active");
      var openTabs = [];
      document.querySelectorAll("article.device[data-dev]").forEach(function(dev) {
        openTabs.push({ dev, tab: dev.querySelector(".tab.active") });
      });
      function reset(ev) {
        if (ev) ev.preventDefault();
        if (openDevice) openDevice.click();
        openTabs.forEach(function(o) {
          if (o.tab) o.tab.click();
        });
        var search2 = document.getElementById("globalSearch");
        if (search2 && search2.value) {
          search2.value = "";
          search2.dispatchEvent(new Event("input", { bubbles: true }));
        }
        document.querySelectorAll(".partition-filter").forEach(function(sel) {
          if (sel.selectedIndex !== 0) {
            sel.selectedIndex = 0;
            sel.dispatchEvent(new Event("change", { bubbles: true }));
          }
        });
        document.querySelectorAll("article.device.show-system-on").forEach(function(d) {
          d.classList.remove("show-system-on");
        });
        document.querySelectorAll("tr.expandable.open, tr.detail.open").forEach(function(r) {
          r.classList.remove("open");
        });
        var close = document.querySelector("#objDrawer .drawer-close");
        if (close && document.getElementById("objDrawer").classList.contains("open")) close.click();
        window.scrollTo({ top: 0, behavior: "smooth" });
      }
      homes.forEach(function(a) {
        a.addEventListener("click", reset);
      });
    })();
    document.querySelectorAll("tr.expandable").forEach(function(row) {
      var detail = row.nextElementSibling;
      if (!detail || !detail.classList.contains("detail")) return;
      row.addEventListener("click", function(ev) {
        if (ev.target.tagName === "A") return;
        row.classList.toggle("open");
        detail.classList.toggle("open");
      });
    });
    document.querySelectorAll(".chip[data-target]").forEach(function(chip) {
      function go() {
        var panel = chip.dataset.target;
        var device = document.querySelector(".device.active") || document.querySelector(".device");
        if (!device) return;
        var tab = device.querySelector('.tab[data-panel="' + panel + '"]');
        if (tab) {
          tab.click();
          (device.querySelector(".tabs") || device).scrollIntoView({ behavior: "smooth", block: "start" });
        }
      }
      chip.addEventListener("click", go);
      chip.addEventListener("keydown", function(e) {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          go();
        }
      });
    });
    var search = document.getElementById("globalSearch");
    if (search) {
      document.addEventListener("keydown", function(e) {
        const editing = e.target instanceof Element && e.target.closest("input, textarea, select, [contenteditable]");
        if (e.key === "/" && !editing && !e.defaultPrevented) {
          e.preventDefault();
          search.focus();
        }
      });
    }
    (function diagramViewer() {
      var HOSTS = ".irule-flow-diagram,.app-pipe-diagram,.app-flow-diagram,.app-obj-flow,.arch-diagram,.diag-host";
      var overlay, viewport, canvas;
      var scale = 1, tx = 0, ty = 0, fit = 1, nat = { w: 0, h: 0 };
      var pointers = {};
      function clamp(s) {
        return Math.max(fit * 0.3, Math.min(fit * 30, s));
      }
      function apply() {
        canvas.style.transform = "translate(" + tx + "px," + ty + "px) scale(" + scale + ")";
      }
      function zoomAt(factor, mx, my) {
        var ns = clamp(scale * factor), f = ns / scale;
        tx = mx - (mx - tx) * f;
        ty = my - (my - ty) * f;
        scale = ns;
      }
      function natSize(svg) {
        function px(v) {
          if (v == null) return NaN;
          v = String(v).trim();
          return /%$/.test(v) ? NaN : parseFloat(v);
        }
        var w = px(svg.getAttribute("width")), h = px(svg.getAttribute("height"));
        if (w > 0 && h > 0) return { w, h };
        var vb = svg.getAttribute("viewBox");
        if (vb) {
          var p = vb.split(/[\s,]+/), vw = parseFloat(p[2]), vh = parseFloat(p[3]);
          if (vw > 0 && vh > 0) return { w: vw, h: vh };
        }
        var r = svg.getBoundingClientRect();
        return { w: r.width || 900, h: r.height || 600 };
      }
      function fitToWindow() {
        var vp = viewport.getBoundingClientRect();
        fit = Math.min(vp.width / nat.w, vp.height / nat.h) * 0.96;
        scale = fit;
        tx = (vp.width - nat.w * scale) / 2;
        ty = (vp.height - nat.h * scale) / 2;
        apply();
      }
      function onMove(e) {
        if (!(e.pointerId in pointers)) return;
        var ids = Object.keys(pointers), vp = viewport.getBoundingClientRect();
        if (ids.length >= 2) {
          var pa = pointers[ids[0]], pb = pointers[ids[1]];
          var pd = Math.hypot(pa.x - pb.x, pa.y - pb.y);
          var pmx = (pa.x + pb.x) / 2, pmy = (pa.y + pb.y) / 2;
          pointers[e.pointerId] = { x: e.clientX, y: e.clientY };
          var a = pointers[ids[0]], b = pointers[ids[1]];
          var cd = Math.hypot(a.x - b.x, a.y - b.y);
          var cmx = (a.x + b.x) / 2, cmy = (a.y + b.y) / 2;
          tx += cmx - pmx;
          ty += cmy - pmy;
          if (pd > 0) zoomAt(cd / pd, cmx - vp.left, cmy - vp.top);
          apply();
        } else {
          var p = pointers[e.pointerId];
          tx += e.clientX - p.x;
          ty += e.clientY - p.y;
          pointers[e.pointerId] = { x: e.clientX, y: e.clientY };
          apply();
        }
      }
      function build() {
        overlay = document.createElement("div");
        overlay.className = "dv-overlay";
        overlay.hidden = true;
        overlay.innerHTML = '<div class="dv-toolbar"><button type="button" class="dv-btn" data-act="out" title="Zoom out" aria-label="Zoom out">\u2212</button><button type="button" class="dv-btn" data-act="reset" title="Fit to window">Fit</button><button type="button" class="dv-btn" data-act="in" title="Zoom in" aria-label="Zoom in">+</button><button type="button" class="dv-btn" data-act="close" title="Close (Esc)" aria-label="Close">\u2715</button></div><div class="dv-viewport"><div class="dv-canvas"></div></div><div class="dv-hint">drag to pan \xB7 scroll or pinch to zoom \xB7 double-click to zoom in</div>';
        document.body.appendChild(overlay);
        viewport = overlay.querySelector(".dv-viewport");
        canvas = overlay.querySelector(".dv-canvas");
        overlay.querySelector(".dv-toolbar").addEventListener("click", function(e) {
          var b = e.target.closest("[data-act]");
          if (!b) return;
          var vp = viewport.getBoundingClientRect();
          if (b.dataset.act === "close") close();
          else if (b.dataset.act === "reset") fitToWindow();
          else {
            zoomAt(b.dataset.act === "in" ? 1.4 : 1 / 1.4, vp.width / 2, vp.height / 2);
            apply();
          }
        });
        viewport.addEventListener("wheel", function(e) {
          e.preventDefault();
          var vp = viewport.getBoundingClientRect();
          zoomAt(Math.exp(-e.deltaY * 16e-4), e.clientX - vp.left, e.clientY - vp.top);
          apply();
        }, { passive: false });
        viewport.addEventListener("dblclick", function(e) {
          var vp = viewport.getBoundingClientRect();
          zoomAt(1.6, e.clientX - vp.left, e.clientY - vp.top);
          apply();
        });
        viewport.addEventListener("pointerdown", function(e) {
          try {
            viewport.setPointerCapture(e.pointerId);
          } catch (_) {
          }
          pointers[e.pointerId] = { x: e.clientX, y: e.clientY };
          viewport.classList.add("grabbing");
        });
        viewport.addEventListener("pointermove", onMove);
        function up(e) {
          delete pointers[e.pointerId];
          try {
            viewport.releasePointerCapture(e.pointerId);
          } catch (_) {
          }
          if (!Object.keys(pointers).length) viewport.classList.remove("grabbing");
        }
        viewport.addEventListener("pointerup", up);
        viewport.addEventListener("pointercancel", up);
        document.addEventListener("keydown", function(e) {
          if (overlay && !overlay.hidden && e.key === "Escape") close();
        });
        window.addEventListener("resize", function() {
          if (overlay && !overlay.hidden) fitToWindow();
        });
      }
      function open(host) {
        var svg = host.querySelector("svg");
        if (!svg) return;
        if (!overlay) build();
        var clone = svg.cloneNode(true);
        clone.removeAttribute("style");
        nat = natSize(svg);
        canvas.textContent = "";
        canvas.style.width = nat.w + "px";
        canvas.style.height = nat.h + "px";
        canvas.appendChild(clone);
        pointers = {};
        overlay.hidden = false;
        document.body.classList.add("dv-open");
        fitToWindow();
      }
      function close() {
        overlay.hidden = true;
        document.body.classList.remove("dv-open");
        canvas.textContent = "";
      }
      function hasExpand(host) {
        for (var i = 0; i < host.children.length; i++) {
          if (host.children[i].classList && host.children[i].classList.contains("dv-expand")) return true;
        }
        return false;
      }
      function decorate(host) {
        if (!host.querySelector("svg") || hasExpand(host)) return;
        if (getComputedStyle(host).position === "static") host.style.position = "relative";
        var btn = document.createElement("button");
        btn.type = "button";
        btn.className = "dv-expand";
        btn.title = "Expand \u2014 pan & zoom";
        btn.setAttribute("aria-label", "Expand diagram");
        btn.textContent = "\u2922";
        btn.addEventListener("click", function(e) {
          e.preventDefault();
          e.stopPropagation();
          open(host);
        });
        host.appendChild(btn);
      }
      function decorateAll() {
        document.querySelectorAll(HOSTS).forEach(decorate);
      }
      decorateAll();
      if (window.MutationObserver) {
        var pending = false;
        new MutationObserver(function() {
          if (pending) return;
          pending = true;
          requestAnimationFrame(function() {
            pending = false;
            decorateAll();
          });
        }).observe(document.body, { childList: true, subtree: true });
      }
    })();
  })();
})();
