proc p {name} {
    upvar 1 $name v
    set unused 1
    set v 2
}
proc q {ns name} {
    namespace upvar $ns $name w
    set junk 3
    set w 4
}
