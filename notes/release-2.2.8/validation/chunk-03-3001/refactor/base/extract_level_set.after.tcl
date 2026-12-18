proc extracted_proc {xName} {
    upvar 1 $xName x
    set x [info level]; puts $x
}

proc g {} {
    set x 1
    extracted_proc x
    puts $x
}
g
