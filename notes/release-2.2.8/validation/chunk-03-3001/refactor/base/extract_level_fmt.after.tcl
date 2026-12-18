proc extracted_proc {} {
    puts [format %d [info level]]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
