# #2183: A parse failure inside `[…]` is reported at the bracket, so its `while executing` frame cannot be built
set c catch
$c {set a 1; set x [list "oops]} m o
puts [dict get $o -errorinfo]
