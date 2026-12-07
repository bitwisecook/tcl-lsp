// tcl-lsp — a language server and toolchain for Tcl
// SPDX-License-Identifier: AGPL-3.0-or-later

import {
  JUSTIFICATIONS,
  STATES,
  cyclonedxDocument,
  effectiveStatements,
  readImport,
  readStatement,
  statementsForComponent,
  type DeviceVex,
  type Statement,
} from "./model";

function element<T extends Element>(root: ParentNode, selector: string): T {
  const node = root.querySelector<T>(selector);
  if (!node) throw new Error(`Missing report VEX control ${selector}`);
  return node;
}

function optionList(select: HTMLSelectElement, labels: Record<string, string>): void {
  for (const [value, label] of Object.entries(labels)) {
    select.add(new Option(label, value));
  }
}

function download(file: string, parts: BlobPart[], type: string): void {
  const url = URL.createObjectURL(new Blob(parts, { type }));
  const link = document.createElement("a");
  link.href = url;
  link.download = file;
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function readDevice(section: HTMLElement): DeviceVex {
  const device: DeviceVex = {
    name: section.dataset.vexName || "BIG-IP device",
    version: section.dataset.vexVersion || "",
    source: (section.dataset.vexSource || "").split(/[/\\]/).pop() || "",
    generated: new Map(),
    reviews: new Map(),
  };
  for (const row of section.querySelectorAll<HTMLElement>("tr[data-vex-id]")) {
    const statement = readStatement(
      {
        id: row.dataset.vexId,
        advisory: row.querySelector("a")?.getAttribute("href"),
        analysis: {
          state: row.dataset.vexState,
          justification: row.dataset.vexJustification,
          detail: row.querySelector("[data-vex-detail]")?.textContent,
        },
      },
      "automated",
    );
    device.generated.set(statement.id, statement);
  }
  return device;
}

function readSaved(payload: string, devices: DeviceVex[]): void {
  const records = JSON.parse(payload) as { device: number; statement: Statement }[];
  if (!Array.isArray(records)) throw new Error("Invalid embedded VEX statements.");
  const reviewed = devices.map(() => new Map<string, Statement>());
  for (const { device, statement } of records) {
    if (
      !Number.isInteger(device) ||
      !reviewed[device] ||
      !statement ||
      !["manual", "imported"].includes(statement.origin)
    ) {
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

function renderRows(
  rows: HTMLTableSectionElement,
  device: DeviceVex,
  edit: (statement: Statement) => void,
  remove: (statement: Statement) => void,
): void {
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
    const colour =
      analysis.state === "exploitable"
        ? "red"
        : ["not_affected", "resolved", "false_positive"].includes(analysis.state)
          ? "green"
          : "amber";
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
      title.textContent = `Automated finding · ${STATES[generated.analysis.state]}`;
      const note = document.createElement("div");
      note.textContent = generated.analysis.detail;
      baseline.append(title, note);
      evidence.append(baseline);
    }

    const source = row.insertCell();
    source.className = "small";
    source.textContent =
      origin === "automated" ? "Automated" : origin === "manual" ? "Manual" : "Imported";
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

function deviceEditor(section: HTMLElement, device: DeviceVex, changed: () => void): void {
  const rows = element<HTMLTableSectionElement>(section, "[data-vex-rows]");
  const add = element<HTMLButtonElement>(section, "[data-vex-add]");
  const form = element<HTMLFormElement>(section, "[data-vex-form]");
  const status = element<HTMLElement>(section, "[data-vex-status]");
  const cve = element<HTMLInputElement>(form, "[name=cve]");
  const state = element<HTMLSelectElement>(form, "[name=state]");
  const justificationLabel = element<HTMLElement>(form, "[data-vex-justification]");
  const justification = element<HTMLSelectElement>(form, "[name=justification]");
  const advisory = element<HTMLInputElement>(form, "[name=advisory]");
  const detail = element<HTMLTextAreaElement>(form, "[name=detail]");
  const importForm = element<HTMLFormElement>(section, "[data-vex-import-form]");
  const component = element<HTMLSelectElement>(importForm, "[name=component]");
  const importSummary = element<HTMLElement>(importForm, "[data-vex-import-summary]");
  const file = element<HTMLInputElement>(section, "[data-vex-file]");
  const importButton = element<HTMLButtonElement>(section, "[data-vex-import]");
  let editingId: string | undefined;
  let candidate: ReturnType<typeof readImport> | undefined;
  let opener: HTMLElement = add;
  optionList(state, STATES);
  justification.add(new Option("Select a justification", ""));
  optionList(justification, JUSTIFICATIONS);

  function notify(message: string, error = false): void {
    status.textContent = message;
    status.classList.toggle("vex-error", error);
  }

  function updateJustification(): void {
    justificationLabel.hidden = state.value !== "not_affected";
    justification.required = !justificationLabel.hidden;
  }

  function open(statement?: Statement): void {
    opener = document.activeElement instanceof HTMLElement ? document.activeElement : add;
    editingId = statement?.id;
    form.reset();
    importForm.hidden = true;
    cve.value = statement?.id || "";
    cve.readOnly = editingId !== undefined;
    state.value = statement?.analysis.state || "in_triage";
    justification.value = statement?.analysis.justification || "";
    advisory.value = statement?.advisory || "";
    detail.value = statement?.analysis.detail || "";
    const verb = statement?.origin === "automated" ? "Review" : "Edit";
    element(form, "[data-vex-form-title]").textContent = statement
      ? `${verb} ${statement.id}`
      : "Add statement";
    updateJustification();
    form.hidden = false;
    (statement ? state : cve).focus();
  }

  function draw(refreshSearch = true): void {
    renderRows(rows, device, open, (statement) => {
      if (editingId === statement.id) form.hidden = true;
      device.reviews.delete(statement.id);
      changed();
      draw();
      add.focus();
      notify(
        `${statement.id} ${device.generated.has(statement.id) ? "restored to the automated finding" : "removed"}. Download the updated report to keep this change.`,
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
            justification: justification.required ? justification.value : undefined,
            detail: detail.value,
            lastUpdated: new Date().toISOString(),
          },
        },
        "manual",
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
        `${statement.id} saved for ${device.name}. Download the updated report to keep this change.`,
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
      candidate = readImport(JSON.parse(await input.text()) as unknown);
      component.replaceChildren(
        ...candidate.components.map((source) => new Option(source.label, source.ref)),
      );
      importSummary.textContent = `Statements will be assigned to ${device.name}${device.version ? ` · TMOS ${device.version}` : ""}.`;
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
    candidate = undefined;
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
      candidate = undefined;
      importForm.hidden = true;
      importButton.focus();
      notify(
        `Imported ${statements.length} ${statements.length === 1 ? "statement" : "statements"} for ${device.name}. Download the updated report to keep them.`,
      );
    } catch (error) {
      notify(error instanceof Error ? error.message : String(error), true);
    }
  });
  draw(false);
}

export function startVexEditor(): void {
  const sections = [...document.querySelectorAll<HTMLElement>("[data-vex]")];
  if (!sections.length) return;

  // This runs before report scripts change the initial DOM. The embedded data
  // and remaining scripts follow in a separate element, so the saved copy never
  // serialises transient UI (including revealed values) from the live report.
  const ending = "</body></html>";
  const shell = document.documentElement.outerHTML;
  const original = shell.endsWith(ending) ? shell.slice(0, -ending.length) : undefined;
  document.addEventListener(
    "DOMContentLoaded",
    () => {
      const assets = element<HTMLElement>(document, "#f5-report-assets");
      const payload = element<HTMLScriptElement>(assets, "#f5-vex-statements");
      const devices = sections.map(readDevice);
      let restoreError = "";
      try {
        readSaved(payload.textContent || "[]", devices);
      } catch (error) {
        restoreError = error instanceof Error ? error.message : String(error);
      }

      const saveButtons = sections.map((section) =>
        element<HTMLButtonElement>(section, "[data-vex-save]"),
      );
      let dirty = false;
      const change = () => {
        dirty = true;
        for (const button of saveButtons) button.disabled = original === undefined;
      };
      const warnUnsaved = (event: BeforeUnloadEvent) => {
        if (dirty) event.preventDefault();
      };
      window.addEventListener("beforeunload", warnUnsaved);
      sections.forEach((section, index) => {
        deviceEditor(section, devices[index], change);
        const status = element<HTMLElement>(section, "[data-vex-status]");
        if (restoreError) {
          status.textContent = `Could not load embedded VEX statements. ${restoreError}`;
          status.classList.add("vex-error");
        }

        element(section, "[data-vex-export]").addEventListener("click", () => {
          download(
            "bigip-vex.cdx.json",
            [JSON.stringify(cyclonedxDocument(devices), null, 2) + "\n"],
            "application/json",
          );
        });
        saveButtons[index].addEventListener("click", () => {
          if (original === undefined) return;
          const copy = assets.cloneNode(true) as HTMLElement;
          const reviews = devices.flatMap((device, i) =>
            [...device.reviews.values()].map((statement) => ({ device: i, statement })),
          );
          const safeJson = JSON.stringify(reviews)
            .replace(/</g, "\\u003c")
            .replace(/>/g, "\\u003e")
            .replace(/&/g, "\\u0026");
          element<HTMLScriptElement>(copy, "#f5-vex-statements").textContent = safeJson;
          download(
            "bigip-report-with-vex.html",
            ["<!DOCTYPE html>\n", original, copy.outerHTML, ending],
            "text/html",
          );
          dirty = false;
          for (const button of saveButtons) button.disabled = true;
          status.textContent = "Updated report downloaded with all current VEX statements.";
          status.classList.remove("vex-error");
        });
      });
      document.dispatchEvent(new Event("f5-vex-changed"));
    },
    { once: true },
  );
}
