proc RemoveThenRead {} {
    interp create child
    set ignored [interp delete child]
    puts [interp eval child {set x 1}]
}
RemoveThenRead
