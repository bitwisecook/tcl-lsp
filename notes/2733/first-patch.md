# #2733 first patch

Apply layers 01 and 02 together for the compiler projection. Layer 03 is an
independent registry prerequisite for the unfinished case. Layer 04 contains
product-facing requirements and is expected to remain red until the server
consumes the projection and the unfinished-descent path is wired.

| Layer | Files | Diff |
| --- | --- | --- |
| 01-observed-offset.patch | red CST, CST segment projection, segmenter | +170 / -5 |
| 02-completed-event-capture.patch | analyser state, event walk, nested read walk, results, per-item setup | +249 / -11 |
| 03-open-event-registry-seam.patch | event declaration registry shape | +43 / -10 |
| 04-product-test-first.patch | native LSP completion tests | +85 / -0 |

The observed offset entry uses the existing segmentation and yields the
original written fragments and command insertion end before compatibility
merging. Default callers get a no-op observer. The opt-in analyser identifies
completed iRules event body spans from original root segments and positioned
realm facts. The ordinary event body walk activates capture only for the
source-exact span. Unchanged original child commands may feed the observer
when their closed Cmd fragment is already segmented for substituted reads.
Changed recovery clones, braced data, indirect or compound head/first
argument, argument expansion, and a child command containing an additional
nested Cmd do not yield a row. Rows describe source positions and literal
heads without asserting runtime binding.

There is no extra lexer pass for complete body or child syntax. The opted-in
per-item path uses the original root segments for an additional realm walk;
namespace-body inspection inside that walk can still segment those regions.
The opt-in adds event selection and transient span sorting, an equality check
of the original and dispatched segment inside proved event bodies, and the
head/first-argument red fragment projection. It retains one row per supported
command and an empty vector in the default AnalysisResult. No source-length
cutoff, copied source, or request-time parsing is introduced. Collection is opt-in. Neither
DB nor server setup enables the collector in this first patch.

The EOF seam separates the registry's shared event argument layout from
its closed-body runtime admission. Its new query consumes an open final
argument index proved by the caller and returns the event body slot. The
remaining compiler hookup must retain CST proof of the original open final
brace prior to diagnostic recovery, segment that region once, and project
its terminal open Cmd with the existing observer. It must reject a
source-written real closer even if another delimiter remains unbalanced.
The LSP hookup still needs a source-stamped sidecar against the existing
Salsa/fresh analysis path, binary search of the retained rows, and head
resolution before the existing subcommand provider. It can leave uncovered
scopes on the existing completion route.

The staged files were run through rustfmt, and each layer passes patch dry
run against the current checkout. Cargo and the LSP tests were not run.
There are no checkout changes. The earlier LSP product receipts and the
integration plan are still the baseline for follow-up verification.
