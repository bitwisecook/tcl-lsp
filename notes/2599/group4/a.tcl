namespace eval lib {
    oo::class create C {
        method go {} { [self class] make }
    }
    oo::objdefine C method make {} { return lib }
}
namespace eval other {
    oo::class create C {}
    oo::objdefine C method make {} { return other }
}
set o [::lib::C new]
puts [[info object class $o] make]
puts [$o go]
puts [::other::C make]
