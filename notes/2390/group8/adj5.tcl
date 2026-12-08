proc p {} {set y [string length $undefined]; return foo}
puts [p]
