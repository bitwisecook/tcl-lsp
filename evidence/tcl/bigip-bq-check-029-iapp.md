# BIGIP-NAME-029: `upvar` name and level forms (iApp implementation)

## Question

Do `upvar 1`, the default level, `#0`, `0`, a qualified source and an array-element source link the expected variable, and may the local name look like an array element?

Selects `variable_alias_local_input`; the vector row `upvar(#0 aaaaa foo(bar))` is `8.4=0 …;8.5+=1 {bad variable name …}`, so F5 is assumed to allow the 8.4 form.

Filed under [bigip-name-029](../bigip/questions/bigip-name-029.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a29 {
  actions { definition {
    implementation {
set bnc_id BIGIP-NAME-029
set bnc_obs {
        lvl1   {proc ::bnq29set {n} {upvar 1 $n v; set v SET}; proc ::bnq29c {} {set x 0; ::bnq29set x; return $x}; ::bnq29c}
        deflt  {proc ::bnq29set2 {n} {upvar $n v; set v DEF}; proc ::bnq29c2 {} {set x 0; ::bnq29set2 x; return $x}; ::bnq29c2}
        abs0   {set ::bnq29g 0; proc ::bnq29a {} {upvar #0 bnq29g v; set v ABS}; ::bnq29a; set ::bnq29g}
        zero   {proc ::bnq29z {} {set x 0; upvar 0 x y; set y ZERO; return $x}; ::bnq29z}
        qual   {namespace eval ::bnq29 {variable q 0}; proc ::bnq29q {} {upvar ::bnq29::q v; set v QUAL}; ::bnq29q; set ::bnq29::q}
        elem   {proc ::bnq29e {} {set a(k) 0; upvar 0 a(k) e; set e ELEM; return $a(k)}; ::bnq29e}
        arrloc {set i [interp create]; set c [catch {interp eval $i {set g 1; upvar #0 g l(bar); set g}} m]; interp delete $i; list $c $m}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_a5e01e86.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
}
catch {uplevel #0 $bnc_w}
    }
    presentation {
    }
  } }
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, iApp implementation

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `execute-action definition`, lines the implementation appended to a file under `/var/tmp`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
CREATE rc=0 $ tmsh create sys application service bnc_a29_svc template /Common/bnc_a29
LOG(create) BNC|BIGIP-NAME-029|iapp|lvl1|0|SET
LOG(create) BNC|BIGIP-NAME-029|iapp|deflt|0|DEF
LOG(create) BNC|BIGIP-NAME-029|iapp|abs0|0|ABS
LOG(create) BNC|BIGIP-NAME-029|iapp|zero|0|ZERO
LOG(create) BNC|BIGIP-NAME-029|iapp|qual|0|QUAL
LOG(create) BNC|BIGIP-NAME-029|iapp|elem|0|ELEM
LOG(create) BNC|BIGIP-NAME-029|iapp|arrloc|0|0 1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
