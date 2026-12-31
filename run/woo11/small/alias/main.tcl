interp alias {} def {} oo::define
oo::class create C {self method f x {return $x}}
def C {self method f args {return $args}}
puts [C f 1 2]
