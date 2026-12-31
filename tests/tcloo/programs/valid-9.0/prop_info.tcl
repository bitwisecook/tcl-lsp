oo::configurable create P {property x y -kind readable z -kind writable}
puts [info class properties P][info class properties P -all -writable]; puts [info object properties [P new] -all]
