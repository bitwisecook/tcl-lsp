"""Record a completed #2992 merge replay in the audit inputs."""
import json
from pathlib import Path
import sys

merge_sha, issue_url, pr = sys.argv[1:]
receipt = "notes/2992/chunk-07/merged-c242/README.md"
updated = {
    "C242": (
        f"Clean merged rust {merge_sha} (PR #{pr}) verifies the exact CLI and settled "
        "LSP witness on Tcl 8.5, 8.6, 9.0 and 9.1. Only the restored call draws W001. "
        "Tcl 8.4 reports the unavailable commands. All seven ensemble-capable native "
        "pins agree on added dispatch and its restoration. The explicit-list, map-query, "
        "namespace fallback and ambiguity controls pass."
    ),
    "C6": (
        f"Clean merged rust {merge_sha}, containing #2811, refuses the rename outside "
        "the export glob on Tcl 8.5–9.1. Both accepted rewrites preserve stdout, stderr "
        "and status on all seven native pins."
    ),
}
findings_path = Path("findings.json")
findings = json.loads(findings_path.read_text())
assert sum(item["key"] in updated for item in findings) == 2
for item in findings:
    key = item["key"]
    if key in updated:
        item["status"] = "verified complete"
        item["evidence"] += (
            f" {updated[key]} [Clean merge receipt]({receipt}) [GitHub verification]({issue_url})"
        )
findings_path.write_text(json.dumps(findings, ensure_ascii=False, indent=2) + "\n")

status_path = Path("status.json")
statuses = json.loads(status_path.read_text())
issue = statuses["2992"]
issue["status"] = "partly fixed"
issue["note"] += (
    f" PR #{pr} merged at {merge_sha}. C242 and C6 are verified complete after a "
    "clean merge replay. C202, C203, C209 and C210 stay open for handoff. "
    f"[Clean merge receipt]({receipt}) [GitHub verification]({issue_url})"
)
status_path.write_text(json.dumps(statuses, ensure_ascii=False, indent=2) + "\n")
