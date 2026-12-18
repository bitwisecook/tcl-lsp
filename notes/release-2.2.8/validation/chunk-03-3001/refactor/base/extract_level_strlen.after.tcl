proc extracted_proc {} {
    puts [expr {[string length [info level]]}]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
