# Audit: iRules registry rows without a command source

2 December 2026. Follows design 393's D36
([open decisions](../../design/registry/spectcl-3/11-open-decisions.md)),
which removed six sanitiser rows for commands BIG-IP 21.1 does not have
(`HTML::encode`, `htmlencode`, `html_encode`, `html_escape`,
`URI::encode_component`, `URI::escape`). Their tell was a `source` that was
empty or only the iRules index.

## Method

Every `CommandSpec` under `rust/tcl-registry/src/commands/irules/` was read
for its `hover.source`. A source is *specific* when it names the command's own
page; an empty source or the namespace index is not. The rows were then
checked against the 21.1 coverage measurement in
[bigip-irule-parser-measurements.md](../../design/f5/bigip-irule-parser-measurements.md)
(*Coverage*: "29 registry iRules specs exist in neither TMM nor the checker"),
which was taken from TMM 21.1's command table and the 21.1 checker. Taint
effects are `tcl diag --dialect f5-irules` runs on this tree.

## Rows with an empty source (16)

| Command | In TMM 21.1 | Taint facts | Effect today |
|---|---|---|---|
| `XML::address`, `XML::collect`, `XML::element`, `XML::event`, `XML::eventid`, `XML::parse`, `XML::release`, `XML::soap`, `XML::subscribe` | no (measurement) | none | `XML::element`'s result is clean: `set e [XML::element]; HTTP::respond 200 content $e` draws no IRULE3001 (it draws IRULE1001/IRULE2002 for the profile and event) |
| `PLUGIN::disable`, `PLUGIN::enable` | no (measurement) | none | none found |
| `PROFILE::httpclass` | no (measurement) | none | none found |
| `accumulate`, `local_port`, `remote_port` | no (measurement) | none | none found |
| `ip_addr` | yes (owner's 21.1 extract) | none | restored with a source (decision 3) |

## Rows with a specific source that 21.1 does not have (8)

These cite real DevCentral or clouddocs pages, but the pages are code-share
procedures called with `call`, not TMM commands, and TMM 21.1 does not
implement them (measurement):

| Command | Taint facts | Effect today |
|---|---|---|
| `http_client_ip` | none | **launders client input**: it returns an address taken from `X-Forwarded-For`, yet `set ip [http_client_ip]` (or `[call http_client_ip]`) then `HTTP::respond 200 content $ip` draws nothing, where `set ip [HTTP::header value X-Forwarded-For]` draws IRULE3001 |
| `xff_list`, `xff_uniq_ordered_ip_list`, `xff_uniq_sorted_ip_list` | none | the same: `set l [call xff_list]; HTTP::header insert X $l` draws nothing |
| `uniq_ordered_ip_list`, `uniq_sorted_ip_list` | none | results are clean whatever their arguments |
| `http_content_len_max` | none | reads `Content-Length`; result clean |
| `HTTP::class` (file `http__class.rs`, spec named `select`) | none | none found |

A built-in row with no taint facts makes its result clean, so a code-share
procedure that reads the request is a taint launderer while it is modelled as
a built-in. When the rule (or a library rule it `call`s) defines the
procedure, the analyser should read that definition instead.

## Proposal (needs the owner's decision)

1. **Remove** the nine `XML::*`, two `PLUGIN::*`, `PROFILE::httpclass`,
   `accumulate`, `local_port` and `remote_port` rows, which 21.1 does not
   implement and no page documents, unless a release that has them is to be
   modelled (then they need a source and a release range).
2. **Remove or re-model** the eight code-share procedures as a library pack of
   procedures (design 307/390), so `call http_client_ip` resolves to its
   definition, and until then mark `http_client_ip`, `xff_list`,
   `xff_uniq_ordered_ip_list`, `xff_uniq_sorted_ip_list` and
   `http_content_len_max` as `client` taint sources.
3. **Check `ip_addr`**, which is in neither list, against 21.1's
   `tmm-tclcmd.tsv` and grammar.
4. **Gate**: a registry test that every iRules row has a specific `source`
   or an evidence reference, so a row without one cannot be added again
   (design 393, *Following the proof*, item 1).

## Decisions (owner, 2 December 2026)

1. **Removed:** the nine `XML::*` rows, `PLUGIN::disable`, `PLUGIN::enable`,
   `PROFILE::httpclass`, `accumulate`, `local_port` and `remote_port`.
   `HTTP::class` stays: it is a documented legacy command whose row drives the
   IRULE2002 deprecation finding (`editors/vscode/testFixture/deprecatedTag.irule`).
2. **Removed** the seven code-share procedures (`http_client_ip`, `xff_list`,
   `xff_uniq_ordered_ip_list`, `xff_uniq_sorted_ip_list`,
   `uniq_ordered_ip_list`, `uniq_sorted_ip_list`, `http_content_len_max`).
   They become VS Code templates that insert the procedure, in
   `rust/tcl-lsp-core/src/snippets.rs` and
   `editors/vscode/snippets/tcl.code-snippets`. **Blocked:** the cited
   clouddocs pages redirect to the site root and no copy of the procedures'
   source was found; the owner is asked for it.
3. **`ip_addr` restored as a current command** (owner check, 2 December
   2026). 21.1.0.1's TMM command table registers it with its own handler,
   separate from `IP::addr`; the grammar is `ip_addr TYPE IP_ADDR`; the man
   page and [F5's page](https://clouddocs.f5.com/api/irules/ip_addr.html)
   say it returns the address of a tmm, tmm interface or localhost,
   introduced in 12.1.0, valid in any event. The 21.1 checker refuses it in
   `RULE_INIT`, so the row excludes that event. The earlier row's claim that
   it was a deprecated alias of `IP::addr` was unfounded, and the quick fix
   it implied would have rewritten a working command into a different one.
4. **Added** `every_irules_spec_cites_a_specific_source`
   (`rust/tcl-registry/src/commands/irules/spec_runtime_test.rs`).

Done on `work`, and on `rust` through bitwisecook/tcl-lsp#2564 (merged
2 December 2026 as `214fd9678`).
