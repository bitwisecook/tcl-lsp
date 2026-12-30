oo::class create C {variable d; method r {} {set d 0; my step; puts [expr {$d + 1}]; return [expr {$d ? "y" : "n"}]}; method step {} {set d 1}}
puts [[C new] r]
