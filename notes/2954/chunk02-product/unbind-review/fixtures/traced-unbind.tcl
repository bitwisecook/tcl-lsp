proc fill {command operation} {upvar 1 missing target; set target 1}
trace add execution unset enter fill
proc p {} {puts [list [info exists missing] [unset -nocomplain missing] [unset missing] $unrelated $missing]}
p
