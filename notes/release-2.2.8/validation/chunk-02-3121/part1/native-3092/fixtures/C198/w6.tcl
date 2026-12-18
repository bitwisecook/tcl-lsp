proc p {opt} {
    while {[info exists multi($opt)]} { break }
}
