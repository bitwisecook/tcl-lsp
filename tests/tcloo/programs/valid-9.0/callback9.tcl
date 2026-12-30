oo::class create C {method go {} {after 0 [callback Tick 1]; after 1 [mymethod Tick 2]}; method Tick {x} {if {$x==2} {set ::d 1}}}
[C new] go; vwait d; puts ok
