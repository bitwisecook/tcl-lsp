oo::configurable create P {property a -get {return [my G]} -set {my S $value}; method G {} {return g}; method S {v} {}}
puts [[P new] configure -a]
