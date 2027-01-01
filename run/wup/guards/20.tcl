proc drop {} {unset -nocomplain ::b}
proc p {} {
 global b
 drop
 if {![info exists b]} {return none}
 puts $b
}
p
