if {![llength [info commands coroutine]]} {
    puts legacy
    exit
}
proc task {} {
    set first [list [set before BEFORE; yield PAUSE]]
    return [list $before $first]
}
puts [coroutine job task]
puts [job AFTER]
