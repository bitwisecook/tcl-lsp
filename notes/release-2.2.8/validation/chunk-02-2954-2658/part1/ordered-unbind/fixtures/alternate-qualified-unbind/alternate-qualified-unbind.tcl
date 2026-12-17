proc p {} {puts [list [unset -nocomplain ::x] [set ::::x 1] [unset ::x] $missing]}
p
