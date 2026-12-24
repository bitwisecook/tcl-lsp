# KCS: feature — BIG-IP CVE applicability (VEX)

> **Audience:** User
> **Type:** Functionality

## Summary

Assess how a BIG-IP configuration affects reviewed CVEs and export the findings as CycloneDX VEX.

## Applies to

tcl-lsp-cli, analyser

## How to use

Open **Security → CVE applicability (VEX)** in the BIG-IP report to see each advisory, its state, and the configuration evidence. The bundled rules cover CVE-2024-25560. Choose **Advisory rules JSON** on the [report generator](https://bitwisecook.github.io/bigip-report/bigip-report-generator/) page or pass `--vex-rules FILE` to `bigip-report-gen` from [bigip-report](https://github.com/bitwisecook/bigip-report) to replace the bundled rules with a reviewed file.

```sh
bigip-report-gen device.ucs --vex -o device.vex.cdx.json
bigip-report-gen device.ucs --include-extras --vex-rules advisories.json --vex-complete -o report.html
```

Use `--vex-complete` only when every input includes all configuration needed by the rules, including the relevant partitions, built-in objects and module configuration. If an export omits relevant configuration, leave the flag off. The rule format and its evidence requirements are described in the [design contract](../../design/f5/bigip-vex.md).

### Add statements to a generated report

1. Select the device and open **Security → CVE applicability (VEX)**.
2. Choose **Add statement** for a new CVE or **Review** on an automated finding. Enter the state and evidence. Choose a justification for **Not affected**. A review keeps the automated evidence available in the row.
3. To bring in existing statements, choose **Import CycloneDX VEX**, select the source component, and confirm the assignment to the current device. The importer accepts device-scoped CVE statements and checks the source TMOS version against the report when both are available.
4. Choose **Download updated report** to create another standalone HTML file containing the statements for all devices. Reopen that file to continue editing. **Export report VEX** downloads the current effective statements as CycloneDX JSON.

These controls work offline, including in reports generated with the query console disabled.

An LSP client can run `workspace/executeCommand` with command `tcl-lsp.bigipVex` and arguments `[uri, rules?, complete?]`. Pass the URI of an open BIG-IP configuration. Pass `null` for the bundled rules when supplying the optional completeness flag. The command returns CycloneDX JSON for the current editor buffer.

## Example

Given this snapshot, CVE-2024-25560 is **not affected** because AFM is explicitly unprovisioned on a release reviewed by the rule.

```text
#TMSH-VERSION: 16.1.3
sys provision afm {
    level none
}
```

The JSON export returns `not_affected` with the justification `requires_configuration`. A snapshot with no AFM provisioning stanza leaves the finding `in_triage`. If AFM is provisioned, the finding also stays in triage because the advisory requires licensing evidence.

![BIG-IP Security report showing a CVE with its provisioning evidence](../../screenshots/bigip-report-vex.png)
