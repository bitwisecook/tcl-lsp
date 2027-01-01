package require tcltest
tcltest::test a {} -body {
 set r [expr {[info exists b] && $b ne {}}]
}
