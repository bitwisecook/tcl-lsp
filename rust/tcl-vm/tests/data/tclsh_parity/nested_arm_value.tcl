proc q1 {} {if 1 {if 1 {set a 5}}}
proc q2 {} {if 1 {switch 1 {1 {set a 5}}}}
proc q3 {} {if 1 {eval {set a 5}}}
proc p {n} {if {$n} {if {$n < 0} {set r neg} else {set r pos}} else {return zero}}
proc q4 {} {if 1 {set a 5}}
proc q5 {} {if 1 {while 0 {}; if 1 {set a 6}}}
proc q6 {} {foreach x {1} {}; if 1 {catch {set a 7}}}
proc q7 {} {if 0 {} else {if 1 {set a 8}}}
proc a5 {} {if 1 {catch {set a 7} m}}
proc a8 {} {if 1 {foreach x {1 2} {set y $x}}}
proc a9 {x} {if {$x} {while 0 {}}; set z 1}
puts [list [q1] [q2] [q3] [p 7] [p -1] [p 0] [q4] [q5] [q6] [q7]]
puts [list [a5] [a8] [a9 1] [a9 0]]
puts [list [eval {if 1 {if 1 {set a 9}}}] [uplevel #0 {if 1 {switch x {x {set b 10}}}}]]
