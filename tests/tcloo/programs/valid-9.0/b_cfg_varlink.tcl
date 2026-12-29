oo::configurable create P {property w h; variable w h; method area {} {expr {$w*$h}}}
set p [P new]; $p configure -w 2 -h 3; puts [$p area]
