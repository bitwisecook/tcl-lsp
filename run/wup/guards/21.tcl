package require tcltest
proc drop {} {unset -nocomplain ::b}
tcltest::test a {} -body {
 drop
 if {![info exists b]} {return none}
 puts $b
}
