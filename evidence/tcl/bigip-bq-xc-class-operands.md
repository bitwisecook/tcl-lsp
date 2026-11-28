# XC: `class match` operands that are getters, literals and getter-like group names

## Question

`experiments/name-handling/f5/requests/xc-translation-source-owners-20261014.md`, Class operands: with one string data group, compare `class match [HTTP::method] equals g`, `class match [IP::client_addr] equals g`, a literal `{[HTTP::method]}` operand, and a group whose name contains `HTTP::method`.

Filed under [xc-translation-source-owners](../bigip/questions/xc-translation-source-owners.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

A data group named `bnc_xcdg_HTTP::method` was refused by the tmsh configuration parser (`the "create" command does not accept wildcard configuration identifiers`), so the getter-like group is named `bnc_xcdg_HTTP_method`.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST {
foreach {l s} {getter {class match [HTTP::method] equals bnc_xcdg} addr {class match [IP::client_addr] equals bnc_xcdg} literal {class match {[HTTP::method]} equals bnc_xcdg} lookup {class lookup {[HTTP::method]} bnc_xcdg} named {class match [HTTP::method] equals bnc_xcdg_HTTP_method}} {
set c [catch {eval $s} r]; log local0. "BNCxc|class-$l|$c|$r"
}
HTTP::respond 200 content ok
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
LOAD rc=1 Syntax Error:(/var/tmp/bnc_845f0168.conf at line: 5) the "create" command does not accept wildcard configuration identifiers
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
