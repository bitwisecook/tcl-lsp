# BIG-IP regression fixtures

These excerpts come from the [tcl-lsp BIG-IP 21 follow-up evidence](https://github.com/bitwisecook/tcl-lsp/tree/6bf8b9079231beea1c0cc0eca2de1bcfe1e994dd/scripts/dev/bigip-probes/results/bigip-21-follow-up).

| Fixture | Source |
| --- | --- |
| `rest-stats.jsonl` | First two iRule stats responses and the first connection stats response in `API-roles-20261208T130715Z.txt`. Lab IPv4 addresses use TEST-NET-1. |
| `fence-responses.txt` | Lines 152, 453, 465 and 1082 of `FENCE-1-20261209T074515Z.txt`, at their original line numbers. |
| `profiler-responses.txt` | Line 407 of `PROF-2-lifecycle-20261209T075251Z.txt`, at its original line number. |
| `tmsh-virtual.txt` | The virtual stanza in `STATE-4-field-getters-20261208T101755Z.txt`. A synthetic following stanza marker bounds the excerpt. |
