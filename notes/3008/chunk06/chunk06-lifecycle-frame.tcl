oo::class create Base {
    constructor {} {
        set frame [info frame 0]
        puts [list constructor [dict get $frame method] [dict get $frame class]]
    }
    destructor {
        set frame [info frame 0]
        puts [list destructor [dict get $frame method] [dict get $frame class]]
    }
    method probe {} {
        set frame [info frame 0]
        puts [list ordinary [dict get $frame method] [dict get $frame class]]
    }
}
oo::class create Kid {superclass Base}
foreach type {Base Kid} {
    puts [list receiver $type]
    set object [$type new]
    $object probe
    $object destroy
}
