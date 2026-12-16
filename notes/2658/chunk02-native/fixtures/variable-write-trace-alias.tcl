proc clear_target {name element operation} {
    upvar 1 $name traced
    unset traced
}
proc p {} {
    upvar 0 target alias
    trace add variable alias write clear_target
    puts [list [set alias 7] [puts "setter returned"] $target]
}
p
