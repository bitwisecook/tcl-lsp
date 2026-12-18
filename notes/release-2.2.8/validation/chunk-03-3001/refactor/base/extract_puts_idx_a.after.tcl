proc extracted_proc {a} {
    puts [lindex [list $a b] 0]
}

proc g {} {
    set x 1
    extracted_proc $a
    puts $x
}
g
