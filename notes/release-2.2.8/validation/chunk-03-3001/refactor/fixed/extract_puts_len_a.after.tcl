proc extracted_proc {a} {
    puts [string length $a]
}

proc g {} {
    set x 1
    extracted_proc $a
    puts $x
}
g
