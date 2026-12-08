proc guard {} {
    if {[incr ::passes] > 1} { puts runaway; exit 1 }
}
proc outer {} {
    set out {}
    foreach a {1 2 3} {
        foreach q {1 2} { lappend out $a$q }
        if {$a == 3} { guard; break }
    }
    return $out
}
proc after_loop {} {
    foreach q {1 2} { lappend out $q }
    guard
    break
}
proc continue_after_inner {} {
    set out {}
    foreach a {1 2} {
        foreach b {x y} { if {$b eq "y"} { lappend out y } }
        if {$a == 1} { continue }
        lappend out a$a
    }
    return $out
}
set ::passes 0
puts [outer]
set ::passes 0
puts [list [catch after_loop r] $r]
puts [continue_after_inner]
