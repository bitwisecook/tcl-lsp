package require tcltest
tcltest::test a {} -body {
 unset -nocomplain b
 set r [expr {[info exists b] && $b ne {}}]
}
