proc p {} {
    puts [list [info exists zz]] ;# TARGET
}
p
