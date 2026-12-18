proc extracted_proc {} {
    puts [info args f]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
