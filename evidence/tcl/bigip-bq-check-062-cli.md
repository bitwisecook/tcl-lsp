# BIGIP-NAME-062: Where procs defined in a cli script live (tmsh `cli script`)

## Question

In which namespace are a cli script's top-level `proc name`, `proc script::name` and a proc defined at run time inside `script::run` created?

The registry models `script::run`, `script::init`, `script::help`, `script::tabc` as entry points (`rust/tcl-registry/src/commands/iapps/script__run.rs`); helper procs must be qualified the way tmsh creates them. The measured relative-`proc` behaviour (BIGIP-NAME-041) makes the 8.4 reading doubtful here.

Filed under [bigip-name-062](../bigip/questions/bigip-name-062.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c62 {
proc bnq62h {} { return [namespace current] }
proc script::bnq62s {} { return [namespace current] }
proc script::run {} {
    set bnc_id BIGIP-NAME-062
    set bnc_obs {
        helper {list [namespace which -command bnq62h] [namespace which -command ::bnq62h] [namespace which -command ::script::bnq62h]}
        scoped {list [namespace which -command bnq62s] [namespace which -command ::script::bnq62s] [namespace which -command ::bnq62s]}
        call   {list [catch {bnq62h} a] $a [catch {bnq62s} b] $b}
        procs  {lsort [info procs ::script::*]}
        inrun  {proc bnq62d {} {namespace current}; list [namespace which -command ::script::bnq62d] [namespace which -command ::bnq62d] [catch {bnq62d} c] $c}
        clean  {foreach c {::bnq62h ::bnq62d ::script::bnq62h ::script::bnq62d ::script::bnq62s} {catch {rename $c {}}}; list}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"
    }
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
OUT BNC|BIGIP-NAME-062|cli|helper|0|::bnq62h ::bnq62h {}
OUT BNC|BIGIP-NAME-062|cli|scoped|0|::script::bnq62s ::script::bnq62s {}
OUT BNC|BIGIP-NAME-062|cli|call|0|0 :: 0 ::script
OUT BNC|BIGIP-NAME-062|cli|procs|0|::script::bnq62s ::script::run
OUT BNC|BIGIP-NAME-062|cli|inrun|0|{} ::bnq62d 0 ::
OUT BNC|BIGIP-NAME-062|cli|clean|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
