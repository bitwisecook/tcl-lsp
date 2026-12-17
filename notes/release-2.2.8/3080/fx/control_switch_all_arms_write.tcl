proc p {y} {set r 0; switch -glob -- $y {a* {set r A} default {set r D}}; puts $r}
p abc
p x
