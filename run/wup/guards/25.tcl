package require tcltest
proc drop {} {unset -nocomplain ::b}
tcltest::test a {} -setup {drop} -body {
 puts [list [info exists b] [expr {[info exists b] ? $b : 0}]]
}
