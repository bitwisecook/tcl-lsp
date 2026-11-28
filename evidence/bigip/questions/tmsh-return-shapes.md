# What do `tmsh::get_config`, `get_field_value`, `get_field_names` and `get_name` return, and how does `$tmsh::argv` resolve?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q23
- **Waiting on it:** 361 (return shapes)
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The registry types these returns without measurement.

## What is needed

A pool with a quoted description and two members; each command's result; the script run with arguments including a braced one.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli | `get_config` returns a one-element list of the object text; `get_name` gives the bare name (`bnc_q23`, also for a `/Common/…` query); `get_type` `ltm pool`; `get_field_names value` / `nested` list field names; `get_field_value` of `description` keeps the quotes (`"two words"`) and of `members` returns a list of `{members NAME {…}}` objects with service names (`:http`, `:webcache`). `$tmsh::argv` is the script name followed by the words of the command line with braces split (`/Common/bnc_cq alpha \{ two words \} gamma`, `argc` 7). | [cli-return-shapes](../../tcl/bigip-bq-cli-return-shapes.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | In an iApp implementation (current folder `/Common/<svc>.app`) the same calls return absolute paths: `get_name` is `/Common/bnc_q23`, members are `/Common/192.0.2.11:http`; a relative `get_config ltm pool bnc_q23` looks in the `.app` folder and fails; `tmsh::argv` is empty (`argc` 0). | [iapp-return-shapes](../../tcl/bigip-bq-iapp-return-shapes.md) |

All evidence files for this question:

- [cli-return-shapes](../../tcl/bigip-bq-cli-return-shapes.md)
- [iapp-return-shapes](../../tcl/bigip-bq-iapp-return-shapes.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q23:

```markdown
- **Q23. Return shapes.** What do `tmsh::get_config`, `get_field_value` and `get_name` return, and how does `$tmsh::argv` resolve from `script::run`? **Open**, for a lab probe ([361](../../design/registry/model/361-spectcl-f5-iapps-tmsh.md)).
```


## What the answers mean

`tmsh::argv` does not preserve Tcl word boundaries from the command line. Names in returned objects are relative to the current folder: relative in a `/Common` `cli script`, absolute in an iApp's `.app` folder.

## Still open

Nothing for 21.x.
