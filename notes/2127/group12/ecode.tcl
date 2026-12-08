foreach s {{expr {1/0}} {string repeat ab 1x} {incr x 1.5} {lindex {a b} x} {format %d x} {string index abc 99999999999999999999}} {
    set ::errorCode NONE
    puts [list $s [catch $s r] $r $::errorCode]
}
