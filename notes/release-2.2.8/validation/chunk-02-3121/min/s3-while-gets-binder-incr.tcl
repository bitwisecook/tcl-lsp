proc p {} {
    set fh [open /dev/null r]
    while {[gets $fh line] >= 0} {
        puts [list $line [incr n]]
    }
    close $fh
}
p
