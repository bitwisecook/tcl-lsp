proc run {s} {uplevel #0 $s}
proc p {} {
 global b
 unset -nocomplain b
 catch [list run {set b 1}]
 puts $b
}
p
