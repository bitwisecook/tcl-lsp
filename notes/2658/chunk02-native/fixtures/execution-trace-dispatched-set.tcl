proc clear_target {command code result operation} {
    if {[lindex $command 1] eq "alias"} {
        upvar 1 alias traced
        unset traced
    }
}
proc p {} {
    upvar 0 target alias
    list [trace add execution set leave clear_target]
    puts [list [[list set] alias 7] [puts "setter returned"] $target]
}
p
