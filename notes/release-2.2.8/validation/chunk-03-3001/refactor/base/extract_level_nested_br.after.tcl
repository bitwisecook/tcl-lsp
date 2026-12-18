proc extracted_proc {} {
    puts [string length [string cat [info level] x]]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
