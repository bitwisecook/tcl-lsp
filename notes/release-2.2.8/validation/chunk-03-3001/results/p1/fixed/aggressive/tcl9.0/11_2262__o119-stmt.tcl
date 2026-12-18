puts "FXMARK 11_2262__o119-stmt"
proc p {g} {
    set count 0
    set runs 0
    set hasdead 1
    while {$hasdead} {
        set hasdead 0
        set l [$g nodes]
        foreach n $l {
            set hasdead 1
            incr count
        }
        incr runs
    }
    puts "$count $runs"
}
