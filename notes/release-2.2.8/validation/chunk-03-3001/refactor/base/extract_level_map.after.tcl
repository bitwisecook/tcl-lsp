proc extracted_proc {} {
    puts [string map [list x [info level]] x]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
