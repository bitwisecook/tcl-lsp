proc p {y} {set r 0; switch -glob -- $y {a* - b* {set r AB} default {set r D}}; puts $r}
p a1
p z
