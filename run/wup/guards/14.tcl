package require tcltest
proc drop {} {unset -nocomplain ::b}
tcltest::test a {} -body {
 drop
 set r [expr {[info exists b] && $b ne {}}]
}
