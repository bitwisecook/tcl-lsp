if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
} else {
    oo::class create K {
        method f args {
            lappend ::log "[self target] $args"
            set r [next {*}$args]
            lappend ::log "filter locals: [lsort [info locals]]"
            return $r
        }
        filter f
        method set {} { my variable v; set v 5; return [info locals] }
        method chk {} { my variable v; return "$v [lsort [info locals]]" }
        method name {} { return [namespace tail [my varname w]] }
        method two {} { my variable a b; set a 1; set b 2; return [lsort [info vars]] }
        method bad {} { my variable x::y }
    }
    K create k
    puts [k set]
    puts [k chk]
    puts [k name]
    puts [k two]
    puts [catch {k bad} m]:$m
    foreach entry $::log { puts $entry }
    set ::log {}
    oo::class create Inner {
        method g args { my variable seen; incr seen; next {*}$args }
        filter g
        method count {} { my variable seen; return $seen }
    }
    Inner create in
    puts [in count]
    puts [in count]
}
