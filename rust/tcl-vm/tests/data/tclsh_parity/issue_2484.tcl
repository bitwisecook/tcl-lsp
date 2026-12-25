# #2484: 8.4: a double read as a string is read back from its 12-digit text, but both engines keep the exact value
set v [expr {1.0/3}]
puts [expr {$v*3 == 1}]
string length $v
puts [expr {$v*3 == 1}]
