oo::configurable create P {property x; constructor args {my configure -x 0 {*}$args}; method show {} {my variable x; return $x}}
P create p -x 3; puts [p show]; puts [p configure -x]
