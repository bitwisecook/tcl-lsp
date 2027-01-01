oo::class create C {superclass oo::object; self {method f {} {return f}; variable cc}; self}
puts [C f]
