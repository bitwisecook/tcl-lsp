proc extracted_proc {} {
    puts [lindex [list [info level]] 0]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
