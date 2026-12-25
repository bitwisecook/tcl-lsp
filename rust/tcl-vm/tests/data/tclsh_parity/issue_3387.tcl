# #3387: TclVM: an array index in an expression read at run time (`expr $e`) is not substituted
proc p {} {set a(x1) 5; set i 1; set e {$a(x$i) + 1}; expr $e}
puts [p]
