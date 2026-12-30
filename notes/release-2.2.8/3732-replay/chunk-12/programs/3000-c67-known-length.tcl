# C67: a list whose length is already known keeps its type in a replacement.
proc rep v {
    if {[info commands ::tcl::unsupported::representation] eq ""} {return unavailable}
    regexp {^value is an? (.*) with a refcount} [::tcl::unsupported::representation $v] _ type
    return $type
}
proc no-op v {string replace $v 1 0 Z}
proc whole v {string replace $v 0 0 Z}
foreach {mode script} {
    direct-no-op {string replace $v 1 0 Z} compiled-no-op {no-op $v}
    direct-whole {string replace $v 0 0 Z} compiled-whole {whole $v}
} {
    foreach known {0 1} {
        set w a
        set v [list $w]
        append unused $v
        if {$known} {string length $v}
        set before [rep $v]
        set answer [eval $script]
        puts "$mode $known $before [rep $v] $answer"
    }
}
