proc p {} {
 global b
 unset -nocomplain b
 if {[catch {uplevel #0 [list source $::f]} m]} {puts $m; return}
 puts $b
}
set f [file join [file dirname [info script]] s.txt]
p
