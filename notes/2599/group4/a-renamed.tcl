namespace eval lib {
    oo::class create C {
        method go {} { [self class] build }
    }
    oo::objdefine C method build {} { return lib }
}
namespace eval other {
    oo::class create C {}
    oo::objdefine C method make {} { return other }
}
set o [::lib::C new]
puts [[info object class $o] build]
puts [$o go]
puts [::other::C make]
