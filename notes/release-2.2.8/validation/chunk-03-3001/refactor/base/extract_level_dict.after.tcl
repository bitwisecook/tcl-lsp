proc extracted_proc {} {
    puts [dict create a [info level]]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
