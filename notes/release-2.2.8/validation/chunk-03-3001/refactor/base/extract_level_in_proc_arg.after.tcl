proc extracted_proc {} {
    puts [list [info level] [info level 0]]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
