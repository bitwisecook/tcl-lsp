proc extracted_proc {} {
    puts [info level -1]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
