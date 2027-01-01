proc p {} {
 global b
 unset b
 catch {uplevel #0 [list set b 1]}
 puts $b
}
set b 0
p
