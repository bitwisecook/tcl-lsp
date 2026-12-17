proc p {} {puts [list [info exists missing] [unset -nocomplain missing] $missing]}
p
