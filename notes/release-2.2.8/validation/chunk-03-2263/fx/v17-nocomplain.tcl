proc p {} { set x 1; puts [unset -nocomplain x]; puts $x }
p
