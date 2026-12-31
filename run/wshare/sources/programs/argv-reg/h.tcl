proc setcnt {} {set ::cnt 5}
proc go {} {foreach n work {puts [$n]}}
proc reg n {lappend ::r $n}
proc rr {} {foreach n $::r {puts [$n]}}
