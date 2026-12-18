proc extracted_proc {} {
    puts [expr 1 + {[info level]} + 2]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
