proc extracted_proc {x} {
    puts [info exists x]
}

proc g {} {
    set x 1
    extracted_proc $x
    puts $x
}
g
