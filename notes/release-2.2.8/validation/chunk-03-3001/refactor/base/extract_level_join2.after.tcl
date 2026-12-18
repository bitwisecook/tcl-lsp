proc extracted_proc {} {
    puts [expr 0 + {[info level]}]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
