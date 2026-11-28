# iRule subcommand forms × events on 21.1 (rule loader)

Measured on 28 November 2026 on the BIG-IP VE lab guest on `tank`, BIG-IP 21.1.0.1 build 0.0.26. Answers the per-form
part of [plan Q15](questions/command-event-compile-matrix.md); the bare-command matrix is
`scripts/dev/bigip-probes/results/21.1-event-matrix.json` (2026-11-20).

## Method

Every synopsis in `rust/tcl-registry/src/commands/irules/*.rs` (form and subcommand rows) was instantiated as its command
plus its leading literal words; the 309 multi-word instantiations (`HTTP::header insert`, `HTTP::cookie
remove`, …) were placed, a dozen per rule, inside `if {0} { … }` in `when EVENT { … }` for each of the
163 events the 21.1 loader accepts ([event set](irule-event-set-21.1.md)), and checked with
`tmsh load sys config merge file … verify` through one tmsh process. A cell was only loaded where the bare command is
valid in that event per the bare matrix, so a refusal here is a refusal of the subcommand, not of the command. A chunk whose
loader message reached mcpd's ~1 KB cut was re-run one form per rule. Argument checking is not covered: only messages
naming the event context count. Driver: `scripts/dev/bigip-probes/bq/formmatrix.py`; full verdicts (non-valid cells only):
`scripts/dev/bigip-probes/results/21.1-subcommand-event-matrix.json`.

An earlier sweep the same day instantiated only the `FormSpec` rows; most of those are generic (`HTTP::header ?subcommand?
?args?`) and collapsed to bare commands, so it re-measured the bare matrix and was discarded. A first subcommand run attributed each loader message to the form one line above it (the loader numbers the rule from `when` as line 1) and was also discarded; direct single-form checks confirmed the corrected numbering.

## Result

24725 cells: 23387 valid, 795 invalid, 543 invalid with
a warning only. Subcommands refused in an event where their bare command is valid, most frequent first:

| Subcommand form | Events refused | Examples (event:verdict) |
|---|---|---|
| `ASN1::element init` | 162 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid-warn, ACCESS_ACL_ALLOWED:invalid-warn, ACCESS_ACL_DENIED:invalid-warn, ACCESS_PER_REQUEST_AGENT_EVENT:invalid-warn … |
| `GTP::header extension` | 162 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid-warn, ACCESS_ACL_ALLOWED:invalid-warn, ACCESS_ACL_DENIED:invalid-warn, ACCESS_PER_REQUEST_AGENT_EVENT:invalid-warn … |
| `event info` | 157 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, ACCESS_ACL_ALLOWED:invalid, ACCESS_ACL_DENIED:invalid, ACCESS_PER_REQUEST_AGENT_EVENT:invalid … |
| `SSL::forward_proxy cert` | 102 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, ACCESS_ACL_ALLOWED:invalid, ACCESS_ACL_DENIED:invalid, ACCESS_PER_REQUEST_AGENT_EVENT:invalid … |
| `SIP::header at` | 18 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `SIP::header exists` | 18 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `SIP::header value` | 18 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `ACCESS::saml assertion` | 16 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, ACCESS_ACL_ALLOWED:invalid, ACCESS_ACL_DENIED:invalid, ACCESS_POLICY_AGENT_EVENT:invalid … |
| `DIAMETER::avp code` | 16 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, DIAMETER_EGRESS:invalid-warn, DIAMETER_INGRESS:invalid-warn … |
| `DIAMETER::header application_id` | 16 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, DIAMETER_EGRESS:invalid-warn, DIAMETER_INGRESS:invalid-warn … |
| `DIAMETER::header command_code` | 16 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, DIAMETER_EGRESS:invalid-warn, DIAMETER_INGRESS:invalid-warn … |
| `DIAMETER::header end_to_end_id` | 16 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, DIAMETER_EGRESS:invalid-warn, DIAMETER_INGRESS:invalid-warn … |
| `DIAMETER::header hop_by_hop_id` | 16 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, DIAMETER_EGRESS:invalid-warn, DIAMETER_INGRESS:invalid-warn … |
| `DIAMETER::header length` | 16 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, DIAMETER_EGRESS:invalid-warn, DIAMETER_INGRESS:invalid-warn … |
| `ACCESS::policy uri` | 15 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, ACCESS_ACL_ALLOWED:invalid, ACCESS_ACL_DENIED:invalid, ACCESS_POLICY_AGENT_EVENT:invalid … |
| `MR::message clone` | 15 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `HTTP::proxy chain` | 12 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid-warn, AVR_CSPM_INJECTION:invalid-warn, ECA_REQUEST_ALLOWED:invalid-warn, ECA_REQUEST_DENIED:invalid-warn … |
| `HTTP::proxy uri-rewrite` | 12 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid-warn, AVR_CSPM_INJECTION:invalid-warn, ECA_REQUEST_ALLOWED:invalid-warn, ECA_REQUEST_DENIED:invalid-warn … |
| `ACCESS::saml authn` | 8 | ACCESS_POLICY_AGENT_EVENT:invalid, ACCESS_POLICY_COMPLETED:invalid, ACCESS_SAML_SLO_REQ:invalid, ACCESS_SAML_SLO_RESP:invalid … |
| `ACCESS::saml slo_req` | 8 | ACCESS_POLICY_AGENT_EVENT:invalid, ACCESS_POLICY_COMPLETED:invalid, ACCESS_SAML_AUTHN:invalid, ACCESS_SAML_SLO_RESP:invalid … |
| `ACCESS::saml slo_resp` | 8 | ACCESS_POLICY_AGENT_EVENT:invalid, ACCESS_POLICY_COMPLETED:invalid, ACCESS_SAML_AUTHN:invalid, ACCESS_SAML_SLO_REQ:invalid … |
| `L7CHECK::protocol set` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `SIP::via sent_by` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `WS::frame drop` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `WS::request extension` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `WS::response extension` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `ACCESS::acl eval` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `ACCESS::acl lookup` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `ACCESS::acl matched` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `ACCESS::acl result` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `BOTDEFENSE::cs_attribute device_id` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `DATAGRAM::ip6 hop_limit` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `DATAGRAM::l2 dest` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `DATAGRAM::udp payload` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `DIAMETER::retransmission action` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `DIAMETER::retransmission_default action` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `LSN::inbound disable` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `LSN::persistence none` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `MQTT::payload append` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |
| `MQTT::payload length` | 6 | ACCESS2_POLICY_EXPRESSION_EVAL:invalid, AVR_CSPM_INJECTION:invalid, ECA_REQUEST_ALLOWED:invalid, ECA_REQUEST_DENIED:invalid … |

## Single-form checks

After the run, some cells were loaded again one form per rule (no chunking, no line attribution). `single-form` is
`invalid` when the loader named the event context; a "not caught before" warning is the matrix's `invalid-warn`.

```text
ACCESS_SAML_SLO_REQ | ACCESS::saml authn | matrix=invalid | single-form=invalid command is not valid in current event context (ACCESS_SAML_SLO_REQ)
ACCESS_SAML_AUTHN | ACCESS::saml authn | matrix=valid | single-form=valid 
HTTP_REQUEST | event info | matrix=invalid | single-form=invalid command is not valid in current event context (HTTP_REQUEST)
SIP_REQUEST | SIP::header value | matrix=invalid-warn | single-form=valid The following errors were not caught before. Please correct the script in order 
HTTP_REQUEST | SIP::header value | matrix=not measured | single-form=invalid The following errors were not caught before. Please correct the script in order 
CLIENT_ACCEPTED | SSL::forward_proxy cert | matrix=not measured | single-form=valid 
HTTP_REQUEST | DIAMETER::header length | matrix=not measured | single-form=invalid The following errors were not caught before. Please correct the script in order 
```

Every rechecked cell agrees with the matrix.
