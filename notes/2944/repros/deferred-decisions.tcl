proc read_child {} {
    interp eval child {set value 42}
}
proc read_missing {} {
    interp eval missing {set value 42}
}
proc probe {pattern} {
    regexp $pattern abc
}
proc guarded {pattern} {
    regexp -- $pattern abc
}
interp create child
puts [list [read_child] [catch {read_missing}] [probe abc] [guarded abc]]
