proc extracted_proc {} {
    puts [info vars ::ns::*]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
