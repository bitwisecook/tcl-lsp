import json, re, collections, score as S
man = S.man
F = S.score(S.load_cli('fixed'), True); B = S.score(S.load_cli('base'), True)
FAM = [
 ('Older: writer command output not tainted even without an alias (regexp/regsub/scan/binary scan/incr)', r'^(a-upvar0-(binscan|incr|regexp|regsub|scan)-|l-direct-(top-)?(binscan|incr|regexp|regsub|scan)$)'),
 ('Older: taint source not recognised ($::argv, $::env(..), global argv, top-level $env())', r'^(f-src-(argv_c|argv_g|env|env_c)|f-src-env-top|l-direct-.*(argv|env))'),
 ('Older: sink not registered (after / trace add variable / namespace eval) or nested in another command (close [open |$x w], puts [eval $x])', r'^(e-sink-(after|trace|nseval|open)-|m-open-nested|m-sink-mid)'),
 ('Older: cross-proc flow (upvar 1/2, upvar #0, global, namespace var written in a helper; caller var read in a helper)', r'^(h-|g-global-cross|g-upvar-hash0-cross|g-upvar-level1|g-proc-arg|k-upvar-(1|2)|older3|k-sink-via-|m-global-helper|m-upvar-hash1)'),
 ('Older: write hidden in a callback or another interpreter alias (trace callback, interp alias to upvar)', r'^(g-trace-write|g-interp-alias-upvar|m-trace-write)'),
 ('Older: namespace-eval frame resolution (8.x falls back to global), variable link read from another frame', r'^(k-nseval-x-vs-colon-x|k-nseval-global-link-x|b-variable-in-nseval)'),
 ('Exposed: alias to an array element, a whole array, or an element named by $k', r'^(d-arr-|i-array)'),
 ('Exposed: qualified-name twins at the root frame (nq::x vs ::nq::x, :::x, upvar 0 ::nq::x read as nq::x, variable v read by name)', r'^(b-root-ns-qualified|b-root-triple-colon|b-upvar-0-toplevel-ns-target|b-variable-toplevel|b-nseval-nested-rel)'),
 ('Exposed: alias taint is lost when the value leaves the proc through return or a call argument', r'^(m-alias-return-flow|m-alias-arg-flow)'),
 ('Exposed: upvar with {*} expansion or a computed link name (opaque; #3095 lists the computed one)', r'^(a-upvar_level0_expand|a-dyn_|k-alias-created-in-loop-pos)'),
 ('Exposed: write through an uplevel/apply script reaching the aliased cell', r'^(g-write-through-uplevel|k-apply-wrapped-link|h-apply-lambda-upvar)'),
 ('Exposed: array set through an alias or global link', r'^(k-arr-alias-wholearray-pos|d-arr-array-set)'),
]
rows = []
used = set()
for title, pat in FAM:
    rx = re.compile(pat)
    names = sorted(n for n, per in F.items() if any(x['o'] == 'FN' for x in per.values()) and rx.search(n) and n not in used)
    used.update(names)
    cells = sum(1 for n in names for x in F[n].values() if x['o'] == 'FN')
    rows.append((title, names, cells))
rest = sorted(n for n, per in F.items() if any(x['o'] == 'FN' for x in per.values()) and n not in used)
out = ['| family | fixtures | FN cells (fixed) |', '|---|---|---|']
for t, names, cells in rows:
    out.append(f'| {t} | {len(names)} | {cells} |')
out.append(f'| unclassified | {len(rest)} | {sum(1 for n in rest for x in F[n].values() if x["o"] == "FN")} |')
out.append('\nunclassified fixtures: ' + ', '.join(rest))
out.append('\n### members\n')
for t, names, cells in rows:
    out.append(f'**{t}**\n\n' + ', '.join(names) + '\n')
open(S.ROOT / 'results/fn-families.md', 'w').write('\n'.join(out))
print('\n'.join(out[:20]))
