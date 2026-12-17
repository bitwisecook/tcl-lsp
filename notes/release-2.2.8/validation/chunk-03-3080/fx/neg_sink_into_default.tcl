proc p {y} {set r [string length $y]; switch -- $y {a {puts A} default {puts $r}}}
p a
p zzz
