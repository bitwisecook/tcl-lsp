oo::class create Q {
    constructor {k} {
        if {$k} {oo::objdefine [self] {forward next my PlainNext; method vol {x} {return $x}}}
    }
    method PlainNext {} {return pn}
    method use {} {return [my next][my vol 2]}
}
Q create s 1; puts [s use]; puts [s next]; puts [s vol 1]
