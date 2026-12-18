proc extracted_proc {a} {
    if {$a > 0} {puts pos} else {puts neg}
}

proc g {} {
    set x 1
    extracted_proc $a
    puts $x
}
g
