proc p {} {
 global b
 array unset b
 catch {uplevel #0 [list set b(x) 1]}
 puts $b(x)
}
p
