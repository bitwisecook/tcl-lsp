proc switch {args} {return ok}
puts [switch -- a {a {interp create child}}; interp eval child {set x 1}]
