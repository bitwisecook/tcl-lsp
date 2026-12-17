proc p {y} {set r 0; switch -glob -- $y {a* {set r A} default {append r g}}; puts $r}
p abc
p x
