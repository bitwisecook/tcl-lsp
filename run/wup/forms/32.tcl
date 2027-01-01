proc p {} {
 global b
 if {[info exists b]} {unset b}
 catch {uplevel #0 [list set b 1]}
 puts $b
}
p
