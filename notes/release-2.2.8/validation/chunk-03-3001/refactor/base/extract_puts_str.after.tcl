proc extracted_proc {} {
    puts [string toupper abc]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
