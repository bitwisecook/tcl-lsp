proc extracted_proc {} {
    foreach i 1 {puts [info level]}
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
