proc p {} {
 global b
 unset -nocomplain b
 catch {after 0 [list set b 1]; update}
 puts $b
}
p
