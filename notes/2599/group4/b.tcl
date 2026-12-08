oo::class create C {
    method go {} { [self class] make }
}
oo::objdefine C {
    method make {} { return c }
}
oo::class create D { superclass C }
set c [C new]
set d [D new]
puts [[info object class $c] make]
puts [$c go]
puts [$d go]
puts [catch {[info object class $d] make} msg]
puts $msg
