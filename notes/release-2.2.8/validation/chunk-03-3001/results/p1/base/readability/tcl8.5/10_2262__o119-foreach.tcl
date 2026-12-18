puts "FXMARK 10_2262__o119-foreach"
proc p {g} {
    set count 0
    set runs 0
    set hasdead 1
    while {$hasdead} {
        set hasdead 0
        foreach n [$g nodes] {
            set hasdead 1
            incr count
        }
        incr runs
    }
    puts "$count $runs"
}
