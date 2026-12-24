puts "patchlevel\t[info patchlevel]"
puts "binary-number\t[expr {![catch {expr {0b10}}]}]"
puts "decimal-prefix\t[expr {![catch {expr {0d10}}]}]"
puts "escape-hex\t[subst {\x4142}]"
puts "escape-wide\t[scan [subst {\U0001F600}] %c]"
puts "escape-octal-length\t[string length [subst {\400}]]"
puts "characters\t[string length [encoding convertfrom utf-8 [binary format H* f09f9880]]]"
puts "float-default\t[expr {1.0/3}]"
set ::tcl_precision 6
set ::release_fact_double 1.0
puts "float-precision\t[expr {$::release_fact_double/3}]"
puts "expr-comments\t[expr {![catch {expr {1 # comment}}]}]"
set ::release_fact_global 1
puts "namespace-fallback\t[expr {![catch {namespace eval ::release_fact_namespace {set release_fact_global}}]}]"
puts "regex-z-anchor\t[expr {![catch {regexp {a\z} a}]}]"
puts "regex-initial-subject\t[expr {[regexp -all {\m\w} {ab cd}] == 2}]"
if {[catch {
    proc ::release_fact_target {} {return original}
    proc ::release_fact_leave {command code result op} {lappend ::release_fact_leaves $result; return callback}
    proc ::release_fact_later {command code result op} {lappend ::release_fact_leaves $result}
    trace add execution ::release_fact_target leave ::release_fact_leave
    trace add execution ::release_fact_target leave ::release_fact_later
    ::release_fact_target
}]} {set ::release_fact_leaves {}}
puts "leave-trace-command-result\t[string equal $::release_fact_leaves {original original}]"
proc ::release_fact_frame {} {
    set marker present
    puts "uplevel-plus\t[expr {![catch {uplevel +0 {set marker}}]}]"
    catch {uplevel -1 {}} result
    puts "uplevel-negative\t[string match {bad level*} $result]"
    catch {upvar b c d} result
    puts "upvar-parity\t[string match {bad level*} $result]"
}
::release_fact_frame
puts "scan-int-narrow\t[scan ffffffff %x]"
puts "scan-int-wide\t[scan 1ffffffff %x]"
puts "scan-binary\t[expr {![catch {scan 101 %b}]}]"
puts "scan-bignum\t[expr {![catch {scan 123 %lld}]}]"
set code [catch {scan 123 %llu} result]
puts "scan-unsigned-bignum\t$code [expr {$code ? $::errorCode : $result}]"
puts "scan-upper-l\t[scan 18446744073709551616 %Ld]"
puts "clock-add\t[expr {![catch {clock add 0 1 day -gmt 1}]}]"
puts "clock-add-unit-prefix\t[expr {![catch {clock add 0 1 d -gmt 1}]}]"
puts "clock-format-ez\t[clock format 0 -format %Ez -gmt 1]"
puts "clock-bad-switch\t[expr {[catch {clock format 0 -bogus 1} message] && [string match {bad switch*} $message]}]"
set code [catch {clock scan 1999 -base 1700000000 -gmt 1} result]
if {$code} {set result [lindex [split $result :] 0]}
puts "clock-free-scan\t$code $result"
puts "clock-scan-out-of-range\t[catch {clock scan 10:4294967306 -base 0 -gmt 1}]"
puts "clock-monotonic\t[expr {![catch {clock monotonic}]}]"
puts "clock-scan-format\t[expr {![catch {clock scan 1970 -format %Y -gmt 1}]}]"
puts "binary-format-m\t[expr {![catch {binary format m 1}]}]"
puts "binary-scan-c-string\t[expr {![catch {binary scan a C text}]}]"
