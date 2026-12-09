proc f {name} {interp create $name; interp eval child {puts [set x VALUE]}}
f child
