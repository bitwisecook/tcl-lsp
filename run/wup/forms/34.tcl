proc p {} {
 upvar #0 cfg b
 unset -nocomplain b
 catch {uplevel #0 [list set cfg 1]}
 puts $b
}
p
