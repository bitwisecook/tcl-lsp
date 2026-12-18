proc extracted_proc {} {
    if {1 > 0} {puts pos} else {puts neg}
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
