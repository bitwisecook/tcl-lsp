proc p {} {expr {1/0}; return foo}
puts [p]
