switch [llength [info commands ::oo::class]] {
    0 {puts legacy}
    default {
        proc describe {frame} {
            set method {}
            switch [dict exists $frame method] {
                1 {set method [dict get $frame method]}
            }
            puts [list [dict exists $frame method] $method [dict get $frame class] [dict exists $frame proc]]
        }
        oo::class create C {
            constructor {} {describe [info frame 0]}
            destructor {describe [info frame 0]}
            method control {} {describe [info frame 0]}
        }
        C create o
        o control
        o destroy
        oo::class create Kid {superclass C}
        Kid create child
        child control
        child destroy
    }
}
