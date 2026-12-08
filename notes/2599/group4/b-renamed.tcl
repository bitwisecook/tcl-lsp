oo::class create C {
    method go {} { [self class] build }
}
oo::objdefine C {
    method build {} { return c }
}
oo::class create D { superclass C }
set c [C new]
set d [D new]
puts [[info object class $c] build]
puts [$c go]
puts [$d go]
puts [catch {[info object class $d] make} msg]
puts $msg
puts [C build]
