proc word_cases {} {
    set rows {}
    foreach script {
        {set x [break]}
        {set x [continue]}
        {list [break]}
        {list [continue]}
        {list x[break]y}
        {list x[continue]y}
        {list [eval break]}
        {list [catch {break}]}
        {list [catch {continue}]}
    } {
        set rc [catch $script result]
        lappend rows [list $script $rc $result ]
    }
    return $rows
}
proc inside_loop {} {
    set seen {}
    for {set i 1} {$i < 5} {incr i} {
        if {$i == 2} {list [continue]}
        if {$i == 4} {list [break]}
        lappend seen $i
    }
    return $seen
}
puts [word_cases]
puts [inside_loop]
