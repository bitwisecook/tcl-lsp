oo::configurable create P {property alpha}
set o [P new]; $o configure -al 3; puts [$o configure -alp]
