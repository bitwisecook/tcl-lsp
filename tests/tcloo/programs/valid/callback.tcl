oo::class create C {
    variable n
    constructor {} {set n 0; after 0 [list [self] tick]; after 0 [namespace code {my Priv 2}]; after 1 [namespace code [list my Priv 3]]}
    method tick {} {incr n}
    method Priv {x} {incr n $x; if {$n >= 6} {set ::done $n}}
}
C new; vwait done; puts $done
