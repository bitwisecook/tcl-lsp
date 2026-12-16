proc p {} { set x 1; foreach i {1 2} { unset -nocomplain x; puts $i }; puts $x }
p
