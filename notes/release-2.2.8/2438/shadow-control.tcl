namespace eval shadow {
    proc list {args} { return {a b c d e f g h i j} }
    proc run {} {
        set l [list a b c]
        puts [lindex $l 9]
    }
}
shadow::run
