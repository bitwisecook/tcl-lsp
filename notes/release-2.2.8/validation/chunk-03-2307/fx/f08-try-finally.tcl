# min 8.6
proc p {} { set r 0; try { set r 5 } finally { set r 6 } }
puts [p]
proc q {} { set r 0; try { set r 5 } on error {} { set r 9 } finally { set z 1 } }
puts [q]
