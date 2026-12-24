proc p {flag x} {set long 1; switch [expr $flag] {1 {puts $long} default {puts no}}}
p {$long==1} 2
