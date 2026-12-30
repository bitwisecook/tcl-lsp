oo::class create C {variable n; method r {} {set n 1; yield; puts $n}; method s {} {set n 7}}
set c [C new]; coroutine co $c r; $c s; co
