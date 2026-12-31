interp create c
c eval {
    proc x {} {return [info frame 0]}
}
puts [c eval x]
