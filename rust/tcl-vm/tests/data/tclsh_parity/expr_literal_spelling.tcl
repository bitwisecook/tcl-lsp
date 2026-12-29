# A string comparison reads a number written in an expression as it is spelt.
proc t {script} {
    puts [list $script [catch {uplevel #0 $script} result] $result]
}
t {expr 01eq1}
t {expr 01 eq 1}
t {expr {1.0 eq 1}}
t {expr 0x10 ne 16}
t {expr 1e2 eq "100.0"}
t {expr true eq 1}
t {expr 010 eq "010"}
t {expr +1 eq 1}
t {expr 1.50}
t {expr (01) eq 1}
t {expr 1?01:2}
t {expr 01}
set a 16
t {expr {0x10 < "0x2z"}}
t {expr {$a eq 0x10}}
t {expr {0x10 == "0x10z"}}
proc p {} {
    list [expr {01 eq 1}] [expr {01 eq "01"}] [expr {0x10 ne 16}] [expr {0x10 < "0x2z"}]
}
t p
t {if {01 eq 1} {set r same} else {set r differ}}
