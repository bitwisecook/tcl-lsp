oo::class create M {variable n; method z {} {set n 8}}
oo::class create C {mixin M; variable n; method r {} {set n 1; my z; puts $n}}
[C new] r
