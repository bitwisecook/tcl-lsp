proc extracted_proc {} {
    for {set i [info level]} {$i < 3} {incr i} {puts $i}
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
