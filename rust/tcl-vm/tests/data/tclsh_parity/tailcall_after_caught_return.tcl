if {![llength [info commands tailcall]]} {puts "no tailcall"; exit}
proc g {} {tailcall set a 0}
puts [list [catch {return -level 2 2} m] $m]
puts [list [catch g m] $m]
puts [list [catch {return -code break -level 0 3} m] $m]
puts [list [catch g m] $m]
