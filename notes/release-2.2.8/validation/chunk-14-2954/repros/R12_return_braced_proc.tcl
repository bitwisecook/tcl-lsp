proc q {} {
    set l {a b c}
    set i 5
    return {[lindex $l $i]}
}
puts [q]
