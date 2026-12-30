# #3378: TclVM: `switch` on an unset element with a computed key runs `default`
proc d {} {set {o p} v; switch -- $a(${o p}) {x {return x} default {return dflt}}}
puts [catch d m]:$m
