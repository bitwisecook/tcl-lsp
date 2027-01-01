proc drop {} {unset -nocomplain ::b}
proc p {} {
 global b
 set b 1; drop
 puts [expr {[info exists b] ? $b : 0}]
}
p
