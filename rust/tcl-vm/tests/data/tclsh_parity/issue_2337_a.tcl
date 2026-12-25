# #2337: VM loses the value of a structured command nested in an `if` arm as the script's value
proc q {} {if 1 {if 1 {set a 5}}}
puts [q]
