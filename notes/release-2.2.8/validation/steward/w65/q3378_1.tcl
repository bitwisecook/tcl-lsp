proc d {} {set {o p} v; switch -- $a(${o p}) {x {return x} default {return dflt}}}
puts [catch d m]:$m
