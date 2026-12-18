proc extracted_proc {} {
    puts [join [list [info level] 3]]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
