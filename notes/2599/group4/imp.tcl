namespace eval lib {
    namespace export C
    oo::class create C {}
    oo::objdefine C method make {} { return lib }
}
namespace eval user {
    namespace import ::lib::C
    puts [C make]
}
