# BIG-IP questions and answers

This directory is the single place where questions that need a BIG-IP appliance are asked and answered. A
question is a file in [`questions/`](questions/README.md). An answer is evidence: a
[Tcl execution evidence](../../docs/design/contracts/tcl-execution-evidence.md) file under `evidence/tcl/` named
`bigip-*.md` when a Tcl script ran (an iRule, `cli script`, iApp implementation, iCall script or on-box `tclsh`), or a
Markdown file here when the observation is appliance behaviour that is not a Tcl execution (the rule loader's verdicts
over many names, `tmsh` commands, configuration references). The question file links its answers; the answer files
link back to the question.

Do not ask BIG-IP questions anywhere else. A design document, plan, work order, test or code comment that needs a
device answer links the question file instead of carrying the question text, and states what it assumes until the
answer exists.

## Asking a question

Copy [`questions/TEMPLATE.md`](questions/TEMPLATE.md) to `questions/<slug>.md`, where the slug names the behaviour, not
the asker (`http-header-name-value-form`, not `check-068`). Fill every field:

- **Asked by.** The document, section and item ID the question came from (`docs/work/name-handling/plan.md` Q16,
  `bigip-name-checks.md` section 6 item 31), and any issue or branch. This is how the agent that asked finds its answer
  and finishes its work. Keep the original item IDs so existing references can be searched.
- **Waiting on it.** The code, tests, registry rows, diagnostics or documents whose behaviour the answer decides, by
  path and test name. An answer is not finished until these are listed, because they are what the answering agent hands
  back.
- **Why it is asked.** The decision the answer changes and what the code assumes today. A reader must be able to tell
  from this section alone whether a given observation answers the question.
- **What is needed.** The exact observations: contexts (TMM `RULE_INIT`, iRule proc, traffic event, `cli script`, iApp
  implementation, APL callback, iCall, on-box `tclsh`), profiles, releases, and the result that would confirm or refute
  each alternative. Say what must not be inferred (a stock `tclsh` result does not answer a TMM question; a load
  acceptance does not show run-time behaviour).
- **Procedure.** The exact rule or script and the traffic, or a pointer to a case in
  [`scripts/dev/bigip-probes/bq/`](../../scripts/dev/bigip-probes/bq/). Optional: the answering agent may write it.
- **Releases wanted.** Which BIG-IP releases must be covered. Only 21.x is in scope for now (owner decision,
  28 November 2026).

Set **Status** to `open`. Add the file to the index in [`questions/README.md`](questions/README.md).

## Answering a question

1. Read the question file and the evidence it already links. Do not rerun an answered variant as if it were missing.
2. Run the probe on a lab unit with the [driver](../../scripts/dev/bigip-probes/bq/README.md): every object it creates
   is checked absent first, deleted afterwards and checked absent again; `tmsh save sys config` is never run.
3. Write one evidence file per script that ran, following the evidence standard: the question it serves, the
   assumptions (release, build, context, profiles, setup, what was reached), the exact script, and the results with
   load acceptance kept separate from run-time results. No content hashes: the bytes in git are the record. Record
   refusals, unreachable cases and infrastructure failures as what they are, never as answers.
4. Add a dated row to the question's **Answers** table: release and build, context, the measured result in one line,
   and links to the evidence. Interpretation goes in **What the answers mean**, separate from the observations.
5. Set **Status** (`answered on <release>`, `partly answered`, `blocked`, or `needs an owner decision`) and list what
   is still open: other releases, contexts or variants.
6. Do not rewrite or delete an earlier answer. A contradicting measurement is a new row; say which conditions differ.
7. Do not change the code that waits on the answer from here; the asking agent consumes the answer.

## Questions that need a person

Some questions are decisions, not measurements: which releases count, whether a destructive check may run, which
rule the code follows until a measurement exists. They live here too, with **Status** `needs an owner decision`, the
options, and the evidence that bears on them. The owner's decision is recorded in the file with its date.

## Lab notes

- Destructive probes are allowed on the lab unit (owner, 28 November 2026): it can be rebuilt. Still restart TMM after
  anything that changes interpreter state, and say so in the evidence.

- The appliance's own `tmsh::log` output from iApp and iCall is throttled after a few lines per invocation
  ("Per-invocation log rate exceeded"); write results to a file instead.
- A `proc` or `rename` that replaces a TMM command at run time stays in every TMM interpreter after its rule is deleted
  and can only be undone by restarting TMM ([shadowing](questions/tmm-command-shadowing.md)). Restart TMM after such a
  probe and record that you did.
- The rule loader refuses non-ASCII UTF-8 of two or three bytes anywhere in a rule, comments included
  ([evidence](irule-source-utf8-21.1.md)); build such strings at run time.
