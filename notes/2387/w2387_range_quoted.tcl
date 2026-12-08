proc p {i} {
    set l {a b c}
    if {$i >= 5} {
        puts "<[lindex $l $i]>"
        puts [lindex $l $i]
    }
}
p 7
p 8
