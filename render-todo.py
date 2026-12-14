import json
from collections import Counter
from pathlib import Path

root = Path(__file__).resolve().parent
issues = json.loads((root / 'audit-history.json').read_text())
statuses = json.loads((root / 'status.json').read_text())
findings = json.loads((root / 'findings.json').read_text())
verified = sum(statuses.get(str(row['number']), {}).get('status') == 'verified complete' for row in issues)
excluded = sum(statuses.get(str(row['number']), {}).get('status') == 'out of scope' for row in issues)
active_findings = sum(item['status'] != 'out of scope' for item in findings)
live_open_path = root / 'current-open.tsv'
live_open = {int(row.split('\t', 1)[0]) for row in live_open_path.read_text().splitlines()} if live_open_path.exists() else None
not_started = sum(not statuses.get(str(row['number'])) for row in issues)
counts = Counter(
    statuses.get(str(row['number']), {}).get('status', 'not started')
    for row in issues
)
counts.pop('out of scope', None)
deferred_security = counts['security deferred']
handed_off = counts['handed off']
owned = len(issues) - excluded - counts['other chat'] - deferred_security - handed_off
owned_open = sum(
    issue['number'] in live_open
    and statuses.get(str(issue['number']), {}).get('status') not in ('out of scope', 'other chat', 'security deferred', 'handed off')
    for issue in issues
) if live_open is not None else None
lines = [
    '# Tcl-LSP issue audit since v2.2.5', '',
    'The release was published on 10 September 2026 at 19:16:09 UTC. The initial inventory has 412 issues, 49 open and 363 closed. Initial `rust` head is `5d64999c9`.', '',
    f'**{verified} of {owned} issues assigned here verified complete.** {counts["other chat"]} issues are assigned to another chat, and {excluded} issue is excluded by request. {deferred_security} security issues are deferred. {handed_off} issue has been handed off. The audit has added {active_findings} findings.', '',
    f'{not_started} issues have no individual review yet.' + (f' {owned_open} issues assigned here were open at the latest GitHub check.' if owned_open is not None else ''), '',
    '`[ ]` means the individual review has not started. `[verified complete]` requires evidence the reported behaviour and its relevant controls pass through the affected product, the fix sits in the shared owning layer, and the fix is merged on `rust`. GitHub closure and labels must also be confirmed. Merge ancestry on its own keeps an issue `[investigating]`. `[behaviour verified]` records passing product and interpreter checks pending proof of the equivalent shared implementation on rust. The linked report is the source for issue scope.', '',
    '`[other chat]` identifies an issue being worked on in a separate chat. Its audit evidence remains visible here. `[handed off]` records evidence for an issue removed from this audit.', '',
    'The [screenshot index](notes/screenshots.md) links to the issue comments with transcribed code and editor details.', '',
    'The [classification note](notes/security-classification.md) records which issues concern explicit security features and the evidence for classifying the active compiler fixes.', '',
    'Correctness fixes take priority. Standalone performance changes are queued for the pass after correctness. Findings that cause incorrect output or an incorrect verdict stay in the correctness queue. Existing measurements stay with their issue or finding.', '',
    'The [residual issue index](notes/residual-issues.md) links structural follow-ups, side findings and performance work to GitHub.', '',
    '## Issue status totals', '',
    '| Status | Issues |', '| --- | ---: |',
    *(f'| {status} | {count} |' for status, count in sorted(counts.items(), key=lambda item: (-item[1], item[0]))),
    '', '## Findings added during the audit', '',
]
for item in findings:
    prefix = f"- [{item['status']}] {item['key']} {item['title']}."
    if number := item.get('github_issue'):
        prefix += f" [Issue #{number}](https://github.com/bitwisecook/tcl-lsp/issues/{number})."
    elif number := item.get('earlier_pr'):
        prefix += f" [Earlier PR #{number}](https://github.com/bitwisecook/tcl-lsp/pull/{number})."
    lines.append(f"{prefix} {item['evidence']}")
groups = (
    ('Added since the initial inventory', [i for i in issues if i.get('added_after_initial_inventory')]),
    ('Open at the start of the audit', [i for i in issues if i['state'] == 'open' and not i.get('added_after_initial_inventory')]),
    ('Closed at the start of the audit', [i for i in issues if i['state'] == 'closed' and not i.get('added_after_initial_inventory')]),
)
for title, rows in groups:
    if not rows:
        continue
    lines += ['', f'## {title} ({len(rows)})', '']
    for issue in rows:
        number = issue['number']
        entry = statuses.get(str(number), {})
        status = entry.get('status', ' ')
        note = entry.get('note', '')
        title = ' '.join(issue['title'].strip().split())
        lines.append(f"- [{status}] [#{number}]({issue['html_url']}) {title}" + (f' — {note}' if note else ''))
output = root / 'TODO.md'
updated = output.with_suffix('.next')
updated.write_text('\n'.join(lines) + '\n')
updated.replace(output)
