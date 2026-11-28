# `cli script`: loading the bundled packages

## Question

plan Q12 follow-up: `package names` in a `cli script` lists only `Tcl`, while iApp and iCall have about 40 packages from `/usr/share/compat-tcl8.4`. Can a `cli script` load them by sourcing the index or extending `auto_path`?

Filed under [scriptd-bundled-packages](../bigip/questions/scriptd-bundled-packages.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

Each step runs in order in the same `cli script` run.

## Script

```tcl-visible
cli script /Common/bnc_cq {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; puts "BQ|cli|$label|$value" }
proc script::run {} {
set bq_obs {
    auto_path {set ::auto_path}
    require-before {list [catch {package require uri} r] $r}
    unknown-handler {package unknown}
    pkgIndex-files {lsort [glob -nocomplain /usr/share/compat-tcl8.4/*/pkgIndex.tcl]}
    source-uri-index {set dir /usr/share/compat-tcl8.4/uri; list [catch {source $dir/pkgIndex.tcl} r] $r}
    require-after-index {list [catch {package require uri} r] $r [catch {uri::split http://h/p?q} s] $s}
    tclPkgUnknown {list [catch {package unknown tclPkgUnknown; package require base64} r] $r}
    names-after {llength [package names]}
}
foreach {bq_l bq_s} $bq_obs {
    set bq_c [catch {eval $bq_s} bq_r]
    if {[string length $bq_r] <= 700} { bq_emit $bq_l "$bq_c|$bq_r"; continue }
    for {set bq_i 0} {$bq_i * 700 < [string length $bq_r]} {incr bq_i} {
        bq_emit "$bq_l#$bq_i" "$bq_c|[string range $bq_r [expr {$bq_i * 700}] [expr {$bq_i * 700 + 699}]]"
    }
}
bq_emit done 1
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
OUT BQ|cli|auto_path|0|/usr/share/compat-tcl8.4/ /usr/share ./lib /usr/lib
OUT BQ|cli|require-before|0|0 1.2.1
OUT BQ|cli|unknown-handler|0|tclPkgUnknown
OUT BQ|cli|pkgIndex-files#0|0|/usr/share/compat-tcl8.4/TclCurl7.22.0/pkgIndex.tcl /usr/share/compat-tcl8.4/asn/pkgIndex.tcl /usr/share/compat-tcl8.4/base64/pkgIndex.tcl /usr/share/compat-tcl8.4/http1.0/pkgIndex.tcl /usr/share/compat-tcl8.4/http2.5/pkgIndex.tcl /usr/share/compat-tcl8.4/iapp/pkgIndex.tcl /usr/share/compat-tcl8.4/ldap/pkgIndex.tcl /usr/share/compat-tcl8.4/md5/pkgIndex.tcl /usr/share/compat-tcl8.4/msgcat1.3/pkgIndex.tcl /usr/share/compat-tcl8.4/opt0.4/pkgIndex.tcl /usr/share/compat-tcl8.4/sha1/pkgIndex.tcl /usr/share/compat-tcl8.4/tclperl/pkgIndex.tcl /usr/share/compat-tcl8.4/tcltest2.2/pkgIndex.tcl /usr/share/compat-tcl8.4/tclxml/pkgIndex.tcl /usr/share/compat-tcl8.4/tls/pkgIndex.tcl /usr/share/compat-tcl8.
OUT BQ|cli|pkgIndex-files#1|0|4/uri/pkgIndex.tcl
OUT BQ|cli|source-uri-index|0|0 {}
OUT BQ|cli|require-after-index|0|0 1.2.1 0 {port {} path p scheme http host h query q pwd {} user {}}
OUT BQ|cli|tclPkgUnknown|0|0 2.4.2
OUT BQ|cli|names-after|0|42
OUT BQ|cli|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
