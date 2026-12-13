proc eval {args} {return {}}; puts [eval {interp create child}]; puts [interp eval child {set x 1}]
