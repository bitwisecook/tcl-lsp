proc p {opt} {
    if {$opt eq "m"} { set x 1 }
    while {[set err [gets stdin l]]} { puts $x; break }
}
