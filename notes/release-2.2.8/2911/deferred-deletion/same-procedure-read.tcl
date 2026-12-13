interp create child
proc RemoveThenRead {} {
    set ignored [interp delete child]
    puts [interp eval child {set x 1}]
}
RemoveThenRead
