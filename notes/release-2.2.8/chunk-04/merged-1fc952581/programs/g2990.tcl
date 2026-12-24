### c109
set "x\[string length abc\]" v
puts "a${x[string length abc]}b"
### c110
puts a"x[string length abc]y
### c111
puts [string length abc][string length xyz]
puts x[string length abc]
### c112
puts "$[string length abc]"
### c112b
set ::BAR 9
puts "$[string range :::BAR 1 6]"
puts "$[string range ab::BAR 2 6]"
### c113
puts "\x[string range abc 2 1]3"
### c113b
puts "\[string range abc 2 1]3"
puts "\\[string range abc 2 1]3"
puts "\u4[string length a]"
puts "\1[string length a]"
puts "\x4[string length a]"
### c112d
set a 5; set a5 7; set ab 4
puts "$a[string length abcde] $a[string range xb 1 1] ${a}[string length abcde]"
### c112e
array set a {3 q}
set a2 z
puts "$a2[string range (3) 0 2]"
### c112f
proc p {} {set v z; puts "$v[string range (3) 0 2] $v[string range ::q 0 2]"}
p
### br
puts "a{[string length abc]" 
puts "a[string range x\{y 1 1]"
proc p {} {puts "a[string range x\{y 1 1]"}
p
proc q {} {puts "a[string range x\"y 1 1][string range x\$y 1 1]y"}
q
### multi
proc q {} {set s "l [string length a] [llength {a b}]\n[string repeat ab 2]\t[string toupper x]"; puts $s; return "v=[string length abc]"}
puts [q]
### c114
puts a[string length abc]\