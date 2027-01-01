package require tcltest
proc drop {} {unset -nocomplain ::b}
tcltest::test a {} -body {
 set b 1; drop
 puts [expr {[info exists b] ? $b : 0}]
}
