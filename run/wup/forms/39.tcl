proc p {} {
 global b
 unset -nocomplain b
 catch {interp eval {} [list set b 1]}
 puts $b
}
p
