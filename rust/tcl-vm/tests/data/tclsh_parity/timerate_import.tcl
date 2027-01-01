# 8.6's `tclIndex` imports `timerate` when it is first used.
proc say c {puts "$c: [catch {uplevel #0 $c} m] $m"}
proc count c {puts "$c: [catch {lindex [uplevel #0 $c] 2} m] $m"}
say {info commands timerate}
if {[package vcompare [info tclversion] 9.0] < 0} {say {namespace origin timerate}}
count {timerate {set x 1} 1 1}
say {info commands timerate}
if {[info tclversion] eq "8.6"} {say {namespace origin timerate}}
if {[package vcompare [info tclversion] 8.6] >= 0} {
    rename timerate {}
    if {[info tclversion] eq "8.6"} {count {timerate {set x 2} 1 1}}
    interp create -safe s
    puts [interp eval s {info commands timerate}]
}
namespace eval a {}
count {namespace eval a {timerate {set x 3} 1 1}}
say {namespace eval a {namespace which timerate}}
say {::a::timerate {} 1}
