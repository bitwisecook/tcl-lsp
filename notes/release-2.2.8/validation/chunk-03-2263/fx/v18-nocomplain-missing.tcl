proc p {} { puts [unset -nocomplain x]; set x 2; puts [unset -nocomplain x]; puts [info exists x] }
p
