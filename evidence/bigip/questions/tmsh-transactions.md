# Is an iApp implementation transactional, which `tmsh::` commands are refused inside a transaction, and does `create` accept `replace-all-with`?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q21
- **Waiting on it:** 361 (tmsh transaction model)
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

Rollback and refused commands decide diagnostics for iApp and `cli script` code.

## What is needed

An error after `tmsh::create` at service creation and on a re-run; each command inside `begin_transaction`; `replace-all-with` on create.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | An uncaught error after `tmsh::create` rolls back everything the run created: at service creation the service itself is not created; on a re-run (`execute-action definition`) the new pool is absent and the previous run's objects stay. Inside the run, `tmsh::get_config` cannot see an object created earlier in the same run. Changing a service variable alone does not re-run the implementation. | [iapp-error-after-create](../../tcl/bigip-bq-iapp-error-after-create.md) · [iapp-rerun-error-after-create](../../tcl/bigip-bq-iapp-rerun-error-after-create.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli | Inside `begin_transaction`: `get_config`, `list` and `show` are refused (`may not be used during an active transaction`), `create` and `modify` are accepted, a nested `begin_transaction` is refused; `cancel_transaction` discards. `tmsh::create {ltm pool … members replace-all-with { … }}` works. | [cli-transaction-surface](../../tcl/bigip-bq-cli-transaction-surface.md) |

All evidence files for this question:

- [cli-transaction-surface](../../tcl/bigip-bq-cli-transaction-surface.md)
- [iapp-error-after-create](../../tcl/bigip-bq-iapp-error-after-create.md)
- [iapp-rerun-error-after-create](../../tcl/bigip-bq-iapp-rerun-error-after-create.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q21:

```markdown
- **Q21. Transactions.** Is an iApp implementation already transactional? Which `tmsh::` commands are refused inside `begin_transaction`? Does `create` accept `replace-all-with`? **Open**, for a lab probe ([361](../../design/registry/model/361-spectcl-f5-iapps-tmsh.md)).
```


## What the answers mean

An iApp implementation behaves as one transaction. Pass multi-word `tmsh::` arguments as one string (the split form failed with `required brace is missing`).

## Still open

Other releases.
