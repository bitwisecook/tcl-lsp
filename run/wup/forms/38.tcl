proc p {} {
 global b
 unset -nocomplain b
 catch {namespace eval :: [list set b 1]}
 puts $b
}
p
