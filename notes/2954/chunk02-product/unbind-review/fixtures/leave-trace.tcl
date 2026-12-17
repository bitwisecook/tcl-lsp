proc restore {cmd code result op} {uplevel 1 {set x 2}}
trace add execution unset leave restore
proc p {} {
    set x 1
    puts [list [info exists x] [unset x] $x]
}
p
