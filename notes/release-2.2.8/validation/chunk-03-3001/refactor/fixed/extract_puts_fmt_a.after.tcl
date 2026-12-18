proc extracted_proc {a} {
    puts [format %d $a]
}

proc g {} {
    set x 1
    extracted_proc $a
    puts $x
}
g
