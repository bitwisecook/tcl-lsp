proc p {} { set a 1; puts mid; set b 2 }
puts [p]
proc q {} { set a 1; set a 2 }
puts [q]
