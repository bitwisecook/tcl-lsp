# Bundled packages: iApp implementation

## Question

plan Q12 (and Q22's package half): which versions of `http`, `uri`, `uuencode`, `sha256` and the other packages that `package names` lists ship with this release, and are they F5's copies or tcllib's? For each name: `package require`, `package present`, the `package ifneeded` script, and `info loaded`.

Filed under [scriptd-bundled-packages](../bigip/questions/scriptd-bundled-packages.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The probe body is identical in every context of this set; only the wrapper and the emitter differ. Each labelled script runs under `catch` with `eval`.

## Script

```tcl-visible
sys application template /Common/bnc_aq {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_d9129775.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_obs {
    names {lsort [package names]}
    each {set out {}; foreach p [lsort [package names]] { set c [catch {package require $p} v]; set pr [catch {package present $p} pv]; lappend out [list $p $c $v $pv] }; set out}
    ifneeded {set out {}; foreach p [lsort [package names]] { foreach v [package versions $p] { lappend out [list $p $v [string range [package ifneeded $p $v] 0 160]] } }; set out}
    loaded-after {info loaded}
    auto_path {set ::auto_path}
    tcllib-markers {set out {}; foreach p {uri http sha256 uuencode base64 md5 json} { if {![catch {package present $p} v]} { lappend out [list $p $v [info exists ::${p}::version] [llength [info commands ::${p}::*]]] } }; set out}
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
    presentation {

    }
  } }
}
sys application service /Common/bnc_aq_svc {
 template /Common/bnc_aq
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
LOG BQ|iapp|names|0|Tcl TclCurl ascii85 asn base64 dom dom::libxml2 http iapp iapp::legacy ldap ldapx md5 msgcat opt puretclparser sgml sgmlparser sha1 sha256 tclparser tclperl tcltest tls uri uri::urn uuencode xml xml::libxml2 xml::tcl xml::tclparser xmldefs xmldep xmlswitch xpath xslt xslt::cache xslt::libxslt xslt::process xslt::resources xslt::utilities yencode
LOG BQ|iapp|each#0|0|{Tcl 0 8.4 8.4} {TclCurl 1 {couldn't load file "/usr/share/compat-tcl8.4/TclCurl7.22.0/libTclCurl7.22.0.so": /usr/share/compat-tcl8.4/TclCurl7.22.0/libTclCurl7.22.0.so: wrong ELF class: ELFCLASS64} {package TclCurl is not present}} {ascii85 0 1.0 1.0} {asn 0 0.8.4 0.8.4} {base64 0 2.4.2 2.4.2} {dom 0 3.2 3.2} {dom::libxml2 0 3.2 3.2} {http 0 2.5.2 2.5.2} {iapp 0 1.5.3 1.5.3} {iapp::legacy 0 1.0.2 1.0.2} {ldap 0 1.8 1.8} {ldapx 1 {can't find package snit} {package ldapx is not present}} {md5 0 2.0.7 2.0.7} {msgcat 0 1.3.3 1.3.3} {opt 0 0.4.4.1 0.4.4.1} {puretclparser 0 3.2 3.2} {sgml 0 1.9 1.9} {sgmlparser 0 1.1 1.1} {sha1 0 2.0.3 2.0.3} {sha256 0 1.0.3 1.0.3} {tclparser 0 3.2 3.2} {tclperl 1
LOG BQ|iapp|each#1|0| {couldn't load file "/usr/share/compat-tcl8.4/tclperl/tclperl.so.3.1": /usr/share/compat-tcl8.4/tclperl/tclperl.so.3.1: undefined symbol: XS_Tcl_eval} {package tclperl is not present}} {tcltest 1 {can't read "debug": no such variable} {package tcltest is not present}} {tls 0 1.6.1 1.6.1} {uri 0 1.2.1 1.2.1} {uri::urn 0 1.0.2 1.0.2} {uuencode 0 1.1.5 1.1.5} {xml 0 3.2 3.2} {xml::libxml2 0 3.2 3.2} {xml::tcl 0 3.2 3.2} {xml::tclparser 0 3.2 3.2} {xmldefs 0 3.2 3.2} {xmldep 1 {can't find package xmldep} {package xmldep is not present}} {xmlswitch 0 3.2 3.2} {xpath 0 1.0 1.0} {xslt 0 3.2 3.2} {xslt::cache 0 3.2 3.2} {xslt::libxslt 0 3.2 3.2} {xslt::process 0 1.1 1.1} {xslt::resources 0 1.3 1.3}
LOG BQ|iapp|each#2|0| {xslt::utilities 0 1.2 1.2} {yencode 0 1.1.3 1.1.3}
LOG BQ|iapp|ifneeded#0|0|{TclCurl 7.22.0 {load /usr/share/compat-tcl8.4/TclCurl7.22.0/libTclCurl7.22.0.so / source /usr/share/compat-tcl8.4/TclCurl7.22.0/tclcurl.tcl}} {ascii85 1.0 {source /usr/share/compat-tcl8.4/base64/ascii85.tcl}} {asn 0.8.4 {source /usr/share/compat-tcl8.4/asn/asn.tcl}} {base64 2.4.2 {source /usr/share/compat-tcl8.4/base64/base64.tcl}} {dom 3.2 { /     ::pkgload /usr/share/compat-tcl8.4/tclxml 0 / }} {dom::libxml2 3.2 { /     ::pkgload /usr/share/compat-tcl8.4/tclxml 1 / }} {http 1.0 tclPkgSetup\ /usr/share/compat-tcl8.4/http1.0\ http\ 1.0\ \{\{http.tcl\ source\ \{httpCopyDone\ httpCopyStart\ httpEof\ httpEvent\ httpFinish\ httpMapReply\ httpProxyRequired\ h} {http 2.5.2 tclPkgSetup\ /usr/share/compat-tc
LOG BQ|iapp|ifneeded#1|0|l8.4/http2.5\ http\ 2.5.2\ \{\{http.tcl\ source\ \{::http::config\ ::http::formatQuery\ ::http::geturl\ ::http::reset\ ::http::wait\ ::http::r} {iapp 1.5.6 {source /usr/share/compat-tcl8.4/iapp/iapp.1.5.6.tcl}} {iapp::legacy 1.0.2 {source /usr/share/compat-tcl8.4/iapp/iapp_legacy.1.0.2.tcl}} {ldap 1.8 {source /usr/share/compat-tcl8.4/ldap/ldap.tcl}} {ldapx 1.0 {source /usr/share/compat-tcl8.4/ldap/ldapx.tcl}} {md5 2.0.7 {source /usr/share/compat-tcl8.4/md5/md5x.tcl}} {md5 1.4.4 {source /usr/share/compat-tcl8.4/md5/md5.tcl}} {msgcat 1.3.3 {source /usr/share/compat-tcl8.4/msgcat1.3/msgcat.tcl}} {opt 0.4.4.1 {source /usr/share/compat-tcl8.4/opt0.4/optparse.tcl}} {puretclparser 3.2 { /     package
LOG BQ|iapp|ifneeded#2|0| require xml::tcl       3.2 /     package require xmldefs /     package require xml::tclparser 3.2 /     package provide puretclparser  3.2 / }} {sgml 1.9 {source /usr/share/compat-tcl8.4/tclxml/sgml-8.1.tcl}} {sgmlparser 1.1 {source /usr/share/compat-tcl8.4/tclxml/sgmlparser.tcl}} {sha1 2.0.3 {source /usr/share/compat-tcl8.4/sha1/sha1.tcl}} {sha1 1.1.0 {source /usr/share/compat-tcl8.4/sha1/sha1v1.tcl}} {sha256 1.0.3 {source /usr/share/compat-tcl8.4/sha1/sha256.tcl}} {tclparser 3.2 { /     ::xml::pkgload /usr/share/compat-tcl8.4/tclxml 0 /     ::xml::parser default tclparser /     package provide tclparser 3.2 / }} {tclperl 3.1 {load /usr/share/compat-tcl8.4/tclperl/tclperl.so.3.1}} {tcltest 2.2.8 {source /
LOG BQ|iapp|ifneeded#3|0|usr/share/compat-tcl8.4/tcltest2.2/tcltest.tcl}} {tls 1.6.1 {source /usr/share/compat-tcl8.4/tls/tls.tcl ;  tls::initlib /usr/share/compat-tcl8.4/tls libtls1.6.1.so}} {uri 1.2.1 {source /usr/share/compat-tcl8.4/uri/uri.tcl}} {uri::urn 1.0.2 {source /usr/share/compat-tcl8.4/uri/urn-scheme.tcl}} {uuencode 1.1.5 {source /usr/share/compat-tcl8.4/base64/uuencode.tcl}} {xml 3.2 { /     ::pkgload /usr/share/compat-tcl8.4/tclxml 0 / }} {xml::libxml2 3.2 { /     ::xml::pkgload /usr/share/compat-tcl8.4/tclxml 1 /     ::xml::parser default libxml2 / }} {xml::tcl 3.2 {source /usr/share/compat-tcl8.4/tclxml/xml__tcl.tcl}} {xml::tclparser 3.2 {source /usr/share/compat-tcl8.4/tclxml/tclparser-8.1.tcl}} {xmldefs 3.2⟦SPACE⟧
LOG BQ|iapp|ifneeded#4|0|{source /usr/share/compat-tcl8.4/tclxml/xml-8.1.tcl}} {xmldep 1.0 {source /usr/share/compat-tcl8.4/tclxml/xmldep.tcl}} {xmlswitch 3.2 {source /usr/share/compat-tcl8.4/tclxml/xmlswitch.tcl}} {xpath 1.0 {source /usr/share/compat-tcl8.4/tclxml/xpath.tcl}} {xslt 3.2 { /     ::pkgload /usr/share/compat-tcl8.4/tclxml 1 / }} {xslt::cache 3.2 {source /usr/share/compat-tcl8.4/tclxml/xsltcache.tcl}} {xslt::libxslt 3.2 { /     ::pkgload /usr/share/compat-tcl8.4/tclxml 1 / }} {xslt::process 1.1 {source /usr/share/compat-tcl8.4/tclxml/process.tcl}} {xslt::resources 1.3 {source /usr/share/compat-tcl8.4/tclxml/resources.tcl}} {xslt::utilities 3.2 {source /usr/share/compat-tcl8.4/tclxml/utilities.tcl}} {yencode 1.1
LOG BQ|iapp|ifneeded#5|0|.3 {source /usr/share/compat-tcl8.4/base64/yencode.tcl}}
LOG BQ|iapp|loaded-after|0|{/usr/share/compat-tcl8.4/tls/libtls1.6.1.so Tls} {/usr/share/compat-tcl8.4/tclxml/libTclxml3.2.so Tclxml}
LOG BQ|iapp|auto_path|0|/usr/share/compat-tcl8.4/ /usr/share ./lib /usr/lib
LOG BQ|iapp|tcllib-markers|0|{uri 1.2.1 0 32} {http 2.5.2 0 0} {sha256 1.0.3 0 0} {uuencode 1.1.5 1 8} {base64 2.4.2 0 3} {md5 2.0.7 1 20}
LOG BQ|iapp|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
