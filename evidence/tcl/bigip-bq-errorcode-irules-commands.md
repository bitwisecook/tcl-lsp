# `errorCode` and `errorInfo` after caught iRules command failures

## Question

plan Q26: which `-errorcode` does a failing iRules command set, can a rule read `$::errorCode` after `catch`, and does `catch` stop an iRules command failure from aborting the rule? Each command is invoked through a variable so the loader does not check its arguments.

Filed under [irules-error-codes](../bigip/questions/irules-error-codes.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

No pool: after `respond-twice` the request has been answered by `HTTP::respond`. `errorCode` is reset to `NONE` before each case so a stale value is visible.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST {
    set cases {
        ip-addr {IP::addr not-an-address equals 1.2.3.4}
        class-missing {class match a equals bnq26_no_such_group}
        header-arity {HTTP::header}
        respond-twice {HTTP::respond 200 content a; HTTP::respond 200 content b}
        tcl-error {error bnq26msg}
        tcl-error-code {error bnq26msg {} {BNQ26 CODE}}
        unknown-cmd {bnq26_no_such_command}
        expr-divide {expr {1 / 0}}
    }
    foreach {l s} $cases {
        set ::errorCode NONE
        set c [catch {eval $s} r]
        regsub -all {[\r\n]+} $::errorInfo { / } ei
        log local0. "BNC26|$l|$c|$r|ec=$::errorCode|local=[info exists errorCode]|ei=[string range $ei 0 160]"
    }
    log local0. "BNC26|reached-end"
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, TMM

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh load sys config merge file`, client traffic, `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
VIRTUAL rc=0
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/x
a HTTP=200
LOG tmm[3744] BNC26|ip-addr|1|bad IP network address format (line 1)     invoked from within "IP::addr not-an-address equals 1.2.3.4"     ("eval" body line 1)     invoked from within "eval $s"|ec=NONE|local=0|ei=bad IP network address format (line 1) /     invoked from within / "IP::addr not-an-address equals 1.2.3.4" /     ("eval" body line 1) /     invoked from within⟦SPACE⟧
LOG tmm[3744] BNC26|class-missing|1|Could not find class bnq26_no_such_group (line 1)     invoked from within "class match a equals bnq26_no_such_group"     ("eval" body line 1)     invoked from within "eval $s"|ec=NONE|local=0|ei=Could not find class bnq26_no_such_group (line 1) /     invoked from within / "class match a equals bnq26_no_such_group" /     ("eval" body line 1) /     invoked
LOG tmm[3744] BNC26|header-arity|1|Invalid number of arguments (line 1)     invoked from within "HTTP::header"     ("eval" body line 1)     invoked from within "eval $s"|ec=NONE|local=0|ei=Invalid number of arguments (line 1) /     invoked from within / "HTTP::header" /     ("eval" body line 1) /     invoked from within / "eval $s"
LOG tmm[3744] BNC26|respond-twice|1|Operation not supported. Multiple redirect/respond invocations not allowed (line 1)     invoked from within "HTTP::respond 200 content b"     ("eval" body line 1)     invoked from within "eval $s"|ec=NONE|local=0|ei=Operation not supported. Multiple redirect/respond invocations not allowed (line 1) /     invoked from within / "HTTP::respond 200 content b" /     ("eval" body⟦SPACE⟧
LOG tmm[3744] BNC26|tcl-error|1|bnq26msg|ec=NONE|local=0|ei=bnq26msg /     while executing / "error bnq26msg" /     ("eval" body line 1) /     invoked from within / "eval $s"
LOG tmm[3744] BNC26|tcl-error-code|1|bnq26msg|ec=BNQ26 CODE|local=0|ei=bnq26msg /     while executing / "error bnq26msg {} {BNQ26 CODE}" /     ("eval" body line 1) /     invoked from within / "eval $s"
LOG tmm[3744] BNC26|unknown-cmd|1|invalid command name "bnq26_no_such_command"|ec=NONE|local=0|ei=invalid command name "bnq26_no_such_command" /     while executing / "bnq26_no_such_command" /     ("eval" body line 1) /     invoked from within / "eval $s"
LOG tmm[3744] BNC26|expr-divide|1|divide by zero|ec=ARITH DIVZERO {divide by zero}|local=0|ei=divide by zero /     while executing / "expr {1 / 0}" /     ("eval" body line 1) /     invoked from within / "eval $s"
LOG tmm[3744] BNC26|reached-end
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
