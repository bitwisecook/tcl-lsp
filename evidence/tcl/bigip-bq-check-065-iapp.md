# BIGIP-NAME-065: `__` section separators, tables and name collisions in APL variables (iApp implementation)

## Question

How are fields with underscores, nested tables and colliding names published as Tcl variables?

`tcl_var_to_apl_name` splits at `__`; a field that itself contains `__` or a table makes the reverse mapping ambiguous, and the code declines some of these (`bigip-conf-rs/crates/bigip-conf/src/apl/variable_names.rs`).

Filed under [bigip-name-065](../bigip/questions/bigip-name-065.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a65 {
  actions { definition {
    implementation {
        set bnc_id BIGIP-NAME-065
        set bnc_obs {
            netvars {lsort [info vars ::net__*]}
            under   {list [info exists ::net__member_addr] [info exists ::net__member__addr]}
            values  {list [catch {set ::net__member_addr} a] $a [catch {set ::net__member__addr} b] $b}
            tblvars {lsort [info vars ::tls__*]}
            tbl     {list [info exists ::tls__members] [array exists ::tls__members] [catch {set ::tls__members} m] $m}
            tblcol  {list [info exists ::tls__members__port] [catch {set ::tls__members__port} m] $m}
        }
        foreach {bnc_l bnc_s} $bnc_obs {
            set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
            set bnc_f [open /var/tmp/bnc_chk_55899df4.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
        }
    }
    presentation {
        section net {
            string member_addr
            string member__addr
        }
        section tls {
            table members {
                string port
            }
        }
    }
  } }
}
sys application service /Common/bnc_a65_svc {
  template /Common/bnc_a65
  variables {
    net__member_addr { value ONE }
    net__member__addr { value TWO }
  }
  tables {
    tls__members {
      column-names { port }
      rows { { row { 443 } } }
    }
  }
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
RUN rc=0
LOG BNC|BIGIP-NAME-065|iapp|netvars|0|::net__member__addr ::net__member_addr
LOG BNC|BIGIP-NAME-065|iapp|under|0|1 1
LOG BNC|BIGIP-NAME-065|iapp|values|0|0 ONE 0 TWO
LOG BNC|BIGIP-NAME-065|iapp|tblvars|0|::tls__members
LOG BNC|BIGIP-NAME-065|iapp|tbl|0|1 0 0 {{{ /     port 443 / }}}
LOG BNC|BIGIP-NAME-065|iapp|tblcol|0|0 1 {can't read "::tls__members__port": no such variable}
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
