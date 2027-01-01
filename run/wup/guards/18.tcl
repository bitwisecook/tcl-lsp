proc drop {n} {upvar 1 $n v; unset -nocomplain v}
proc p {} {
 set b 1; drop b
 puts [expr {[info exists b] ? $b : 0}]
}
p
