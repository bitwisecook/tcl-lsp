proc p {y} {set r [string length $y]; switch -glob -- $y {a* - b* {puts AB} default {puts $r}}}
p a
p zzz
