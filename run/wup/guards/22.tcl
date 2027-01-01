package require tcltest
proc drop {} {unset -nocomplain ::b}
tcltest::test a {} -body {
 drop
 catch {set b}
}
