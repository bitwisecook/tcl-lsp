proc p {} {puts [list [info exists missing] [unset missing] $missing]}
p
