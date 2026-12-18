proc extracted_proc {} {
    if {[info level] > 1} {puts deep}
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
