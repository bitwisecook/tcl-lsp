oo::configurable create P {property x}
set o [P new]; $o configure -x 1
oo::objdefine $o {property k; self; method s {} {return s}}
puts [$o s]
