oo::class create C {variable n; method r {} {set n 1; set [my varname n] 3; puts $n; set [namespace current]::n 4; puts $n}}
[C new] r
