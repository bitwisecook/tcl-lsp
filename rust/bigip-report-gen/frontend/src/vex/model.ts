// tcl-lsp — a language server and toolchain for Tcl
// SPDX-License-Identifier: AGPL-3.0-or-later

export const STATES = {
  in_triage: "In triage",
  exploitable: "Exploitable",
  not_affected: "Not affected",
  resolved: "Resolved",
  false_positive: "False positive",
} as const;

export const JUSTIFICATIONS = {
  code_not_present: "Code not present",
  code_not_reachable: "Code not reachable",
  requires_configuration: "Requires configuration",
  requires_dependency: "Requires dependency",
  requires_environment: "Requires environment",
  protected_by_compiler: "Protected by compiler",
  protected_at_runtime: "Protected at runtime",
  protected_at_perimeter: "Protected at perimeter",
  protected_by_mitigating_control: "Protected by a mitigating control",
} as const;

export interface Statement {
  id: string;
  advisory?: string;
  origin: "automated" | "manual" | "imported";
  analysis: {
    state: keyof typeof STATES;
    detail: string;
    justification?: keyof typeof JUSTIFICATIONS;
    lastUpdated?: string;
  };
}

export interface DeviceVex {
  name: string;
  source: string;
  version: string;
  generated: Map<string, Statement>;
  reviews: Map<string, Statement>;
}

type RecordValue = Record<string, unknown>;

function record(value: unknown): RecordValue {
  return value !== null && typeof value === "object" ? (value as RecordValue) : {};
}

function string(value: unknown): string {
  return typeof value === "string" ? value.trim() : "";
}

function known<Key extends string>(values: Record<Key, string>, value: string): value is Key {
  return Object.prototype.hasOwnProperty.call(values, value);
}

export function advisoryUrl(value: unknown): string | undefined {
  const text = string(value);
  if (!text) return undefined;
  const url = new URL(text);
  if (url.protocol !== "https:" || url.username || url.password || text.length > 2048) {
    throw new Error("Enter an HTTPS advisory URL.");
  }
  return url.href;
}

export function readStatement(value: unknown, origin: Statement["origin"]): Statement {
  const raw = record(value);
  const input = record(raw.analysis);
  const id = string(raw.id).toUpperCase();
  if (!/^CVE-\d{4}-\d{4,31}$/.test(id)) throw new Error("Enter a valid CVE ID.");
  const state = string(input.state);
  if (!known(STATES, state)) throw new Error(`${id} has an unsupported VEX state.`);
  const detail = string(input.detail);
  if (!detail || detail.length > 10000)
    throw new Error(`${id} needs evidence or rationale of up to 10,000 characters.`);
  const justification = string(input.justification);
  if ((justification || state === "not_affected") && !known(JUSTIFICATIONS, justification)) {
    throw new Error(`${id} needs a CycloneDX justification for this assessment.`);
  }
  const timestamp = string(input.lastUpdated);
  const lastUpdated =
    timestamp && Number.isFinite(Date.parse(timestamp))
      ? new Date(timestamp).toISOString()
      : undefined;
  return {
    id,
    origin,
    advisory: advisoryUrl(raw.advisory),
    analysis: {
      state,
      detail,
      justification: known(JUSTIFICATIONS, justification) ? justification : undefined,
      lastUpdated,
    },
  };
}

export function effectiveStatements(device: DeviceVex): Statement[] {
  const combined = new Map([...device.generated, ...device.reviews]);
  return [...combined.values()].sort((a, b) => a.id.localeCompare(b.id));
}

interface ImportComponent {
  ref: string;
  label: string;
  version: string;
}

export function readImport(document: unknown): {
  components: ImportComponent[];
  vulnerabilities: unknown[];
} {
  const doc = record(document);
  if (
    doc.bomFormat !== "CycloneDX" ||
    !["1.4", "1.5", "1.6", "1.7"].includes(string(doc.specVersion)) ||
    !Array.isArray(doc.components) ||
    !Array.isArray(doc.vulnerabilities)
  ) {
    throw new Error("Choose a CycloneDX JSON document with components and VEX statements.");
  }
  const components = doc.components
    .map((value: unknown): ImportComponent => {
      const entry = record(value);
      const ref = string(entry["bom-ref"]);
      const version = string(entry.version);
      const properties = Array.isArray(entry.properties) ? entry.properties.map(record) : [];
      const snapshot = properties.find((p) => p.name === "tcl-lsp:bigip:snapshot");
      const name = string(snapshot?.value) || string(entry.name) || ref;
      return { ref, version, label: [name, version, ref].filter(Boolean).join(" · ") };
    })
    .filter((entry) => entry.ref);
  if (!components.length || new Set(components.map((c) => c.ref)).size !== components.length) {
    throw new Error("The file needs components with distinct CycloneDX references.");
  }
  return { components, vulnerabilities: doc.vulnerabilities as unknown[] };
}

function normalVersion(version: string): string {
  return version.replace(/^(\d+\.\d+\.\d+)\.0$/, "$1");
}

export function statementsForComponent(
  document: ReturnType<typeof readImport>,
  reference: string,
  device: DeviceVex,
): Statement[] {
  const component = document.components.find((c) => c.ref === reference);
  if (!component) throw new Error("Select a source component.");
  if (
    device.version &&
    component.version &&
    normalVersion(device.version) !== normalVersion(component.version)
  ) {
    throw new Error(
      `Source TMOS ${component.version} differs from this device’s TMOS ${device.version}.`,
    );
  }
  const statements = new Map<string, Statement>();
  for (const entry of document.vulnerabilities) {
    const vulnerability = record(entry);
    const targets = Array.isArray(vulnerability.affects) ? vulnerability.affects.map(record) : [];
    const target = targets.find((affect) => affect.ref === reference);
    if (!target) continue;
    if (
      target.versions !== undefined &&
      (!Array.isArray(target.versions) || target.versions.length)
    ) {
      throw new Error(
        "This component has version-scoped statements. Add the assessed statements manually.",
      );
    }
    const advisories = Array.isArray(vulnerability.advisories)
      ? vulnerability.advisories.map(record)
      : [];
    const advisory = advisories.find((entry) => string(entry.url).startsWith("https://"))?.url;
    const statement = readStatement({ ...vulnerability, advisory }, "imported");
    if (statements.has(statement.id) || device.reviews.has(statement.id)) {
      throw new Error(
        `${statement.id} already has a statement. Edit or remove it before importing.`,
      );
    }
    statements.set(statement.id, statement);
  }
  if (!statements.size) throw new Error("The selected component has no VEX statements to import.");
  return [...statements.values()];
}

export function cyclonedxDocument(devices: DeviceVex[]): unknown {
  const serial = globalThis.crypto?.randomUUID?.();
  return {
    $schema: "http://cyclonedx.org/schema/bom-1.6.schema.json",
    bomFormat: "CycloneDX",
    specVersion: "1.6",
    version: 1,
    ...(serial ? { serialNumber: "urn:uuid:" + serial } : {}),
    components: devices.map((device, i) => ({
      type: "firmware",
      "bom-ref": `bigip-${i + 1}`,
      group: "F5",
      name: "BIG-IP",
      version: device.version || undefined,
      properties: [
        { name: "tcl-lsp:bigip:snapshot", value: device.source || device.name },
        { name: "tcl-lsp:bigip:device", value: device.name },
      ],
    })),
    vulnerabilities: devices.flatMap((device, i) =>
      effectiveStatements(device).map((statement) => {
        const ref = `bigip-${i + 1}`;
        const generated = device.generated.get(statement.id);
        const properties: { name: string; value: string }[] = [
          { name: "tcl-lsp:bigip:vex:origin", value: statement.origin },
        ];
        if (generated && statement !== generated) {
          properties.push(
            { name: "tcl-lsp:bigip:vex:generated-state", value: generated.analysis.state },
            { name: "tcl-lsp:bigip:vex:generated-detail", value: generated.analysis.detail },
          );
        }
        return {
          "bom-ref": `${ref}-${statement.id}`,
          id: statement.id,
          advisories: statement.advisory ? [{ url: statement.advisory }] : undefined,
          analysis: statement.analysis,
          affects: [{ ref }],
          properties,
        };
      }),
    ),
  };
}
