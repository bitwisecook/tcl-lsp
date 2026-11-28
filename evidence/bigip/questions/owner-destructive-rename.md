# May the check that renames a built-in iRules command (BIGIP-NAME-055) run?

- **Status:** needs an owner decision
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 3; BIGIP-NAME-055
- **Waiting on it:** BIGIP-NAME-055
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

Renaming a built-in affects every rule on the appliance.

## What is needed

Permission and a disposable unit.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Not run as written. The shadowing sequence renamed `HTTP::host` to a saved name, wrapped it, and renamed it back; it worked and was restored without a restart. See the shadowing question. | [shadow-b2-rename-wrap-host](../../tcl/bigip-bq-shadow-b2-rename-wrap-host.md) · [shadow-b7-restore-by-rename](../../tcl/bigip-bq-shadow-b7-restore-by-rename.md) |

All evidence files for this question:

- [shadow-b2-rename-wrap-host](../../tcl/bigip-bq-shadow-b2-rename-wrap-host.md)
- [shadow-b7-restore-by-rename](../../tcl/bigip-bq-shadow-b7-restore-by-rename.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 3:

```markdown
3. **May the destructive check run?** BIGIP-NAME-055 renames a built-in iRules
   command and renames it back. It needs explicit permission and a disposable
   unit.
```

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-055:

````markdown
#### BIGIP-NAME-055 — `rename` of a protocol command (lab only)

- **Question.** Can a built-in iRules command be renamed, and does the old name stop resolving?
- **Why the toolchain needs it.** If built-ins can be renamed at run time, a `rename` in rule text invalidates the registry's static binding for that name on that TMM; the analyser needs to know whether to honour or refuse such renames.
- **Environments.** TMM `RULE_INIT`, disposable lab unit only.
- **Already on record.** 21.1.0.1: `rename` works for procs when reached through evaluated text; a literal `rename` in rule source is rejected at load (`docs/design/f5/bigip-irule-parser-measurements.md` §4b, §5). Renaming a built-in is not measured.
- **Note.** **Risk.** The script renames `IP::tos` and renames it straight back, on every TMM. If the last element of the result is empty the command was not restored on that TMM: restart TMM (`bigstart restart tmm`) before any other test. Do not run on a unit that carries traffic. The temporary name deliberately does not start with `bnq`, so the harness wipe cannot delete it.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-055
    set bnc_obs {
        ren {set c [catch {rename ::IP::tos ::bnc_keep55} m]; set w [list [namespace which -command ::IP::tos] [namespace which -command ::bnc_keep55]]; set b [catch {rename ::bnc_keep55 ::IP::tos} m2]; list $c $m $w $b $m2 [namespace which -command ::IP::tos]}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `ren` | `0` `0 {} {{} ::bnc_keep55} 0 {} ::IP::tos` | S if `IP::tos` is an ordinary command in `::IP` | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

The rename itself is now on record; the check as specified still needs the owner's permission.

## Still open

The owner's decision on 055 as written.
