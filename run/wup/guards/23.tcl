package require tcltest
proc drop {} {unset -nocomplain ::b}
tcltest::test a {} -cleanup {drop} -body {
 set b 1
 puts [expr {[info exists b] ? $b : 0}]
}
