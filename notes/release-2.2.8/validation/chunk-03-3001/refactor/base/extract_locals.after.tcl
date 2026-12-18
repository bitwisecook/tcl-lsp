proc extracted_proc {} {
    puts [lsort [info locals]]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
