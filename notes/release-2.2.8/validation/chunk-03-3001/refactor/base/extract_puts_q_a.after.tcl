proc extracted_proc {a} {
    puts "x=$a"
}

proc g {} {
    set x 1
    extracted_proc $a
    puts $x
}
g
