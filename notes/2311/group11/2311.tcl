namespace eval ns {
    set x world
    proc up {vn} {upvar 1 $vn v; return $v}
    puts [up x]
}
