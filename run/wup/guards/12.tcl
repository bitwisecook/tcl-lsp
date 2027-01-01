package require tcltest
proc drop {} {unset -nocomplain ::b}
tcltest::test a {} -body {
 set b 1; drop
 if {[info exists b] && $b ne {}} {puts $b}
}
