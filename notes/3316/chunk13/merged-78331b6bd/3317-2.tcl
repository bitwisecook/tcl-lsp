proc p {x} {
    if {[catch {return -code error $x} e]} {puts E:$e}
}
p boom
