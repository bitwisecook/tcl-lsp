proc clear_target {command code result operation} {
    if {[lindex $command 1] eq "alias"} {
        upvar 1 alias traced
        unset traced
    }
}
interp alias {} registerLeave {} trace add execution
proc p {} {
    upvar 0 target alias
    registerLeave set leave clear_target
    puts [list [set alias 7] [puts "setter returned"] $target]
}
p
