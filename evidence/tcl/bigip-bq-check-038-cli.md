# BIGIP-NAME-038: A lone `$`, `$$`, `$(`, and an unterminated index (tmsh `cli script`)

## Question

Is a `$` that is not followed by a name left as a literal, is `$(k)` an element of the empty-named array, and is `$name(` without `)` an error?

`scan_var_ref` (`rust/tcl-lexer/src/word_parts.rs`); `VarSyntax::has_expr_sugar` is false for the Tcl family, so `$(…)` is an empty-name array read, not an expression.

Filed under [bigip-name-038](../bigip/questions/bigip-name-038.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c38 {
proc script::run {} {
    set bnc_id BIGIP-NAME-038
    set bnc_obs {
        def    {set bnq38 V; list}
        lone   {set r "a$"}
        double {set r "$$bnq38"}
        space  {set r "$ x"}
        paren  {catch {eval {set r "$bnq38(k"}} m; set m}
        noname {set (k) E; set r $(k); unset {}; set r}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, tmsh `cli script`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh run cli script`, standard output
- Exit status: decoded below
- Standard output: decoded below
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
RUN rc=0
OUT BNC|BIGIP-NAME-038|cli|def|0|
OUT BNC|BIGIP-NAME-038|cli|lone|0|a$
OUT BNC|BIGIP-NAME-038|cli|double|0|$V
OUT BNC|BIGIP-NAME-038|cli|space|0|$ x
OUT BNC|BIGIP-NAME-038|cli|paren|0|missing )
OUT BNC|BIGIP-NAME-038|cli|noname|0|E
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
