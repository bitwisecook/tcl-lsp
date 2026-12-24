### s1
proc p {} {set long 1; switch a "a {puts \[set long\]}"}
p
### s2
proc p {} {set long 1; switch -exact -- a "a {puts \[set long\]}"}
p
### s3
proc p {} {set long 1; switch a "b {puts no} default {puts \[set long\]}"}
p
### s4
proc p {} {set long 1; switch a "a - b {puts \[set long\]}"}
p
### s5
proc p {} {set long 1; switch a "a {puts \$long}"}
p
### s6
proc p {} {set long 1; set r [switch a "a {set long}"]; puts $r}
p
### s7
proc p {} {set long 1; switch a "a {incr long; puts \[set long\]}"}
p
### s8
proc p {} {set n long; set long 1; switch a "a {puts \[set $n\]}"}
p
### s9
proc p {} {set long 1; switch a a "puts \[set long\]"}
p
### s10
proc p {} {set long 1; switch a "a {puts \[string length \[set long\]\]}"}
p
### s11
proc p {} {set long 1; switch -regexp a "a {puts \[set long\]}"}
p
### s12
proc p {} {set long 1; set x 2; switch a "a {puts \[expr {\$long+\$x}\]}"}
p
### s13
proc p {} {set long 1; switch a "a {puts \[info exists long\]}"}
p
### t1
proc p {} {set long 1; switch a "a {puts hi\\n}"; puts $long}
p
### t2
proc p {} {set long 1; switch {a b} "a\\ b {puts yes} default {puts no}"; return $long}
puts [p]
### t3
proc p {v} {switch $v "a {return \[string length abc\]} default {return no}"}
puts [p a][p b]
### t4
proc p {v} {foreach x {1 2 3} {switch $v "a {if {\$x == 2} {break}}"}; return $x}
puts [p a][p b]
### t5
proc p {v} {set r {}; switch $v "a {set r \[list 1\]} default {lappend r \$v}"; return $r}
puts [p a][p b]
### t6
switch a "a {set g \[string length abc\]}"
puts $g
### t7
proc p {} {set long 1; switch a {a {puts [set long]}}}
p
### t8
proc p {} {set long 1; switch a "a {puts [set long]}"}
p
