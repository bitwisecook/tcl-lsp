proc use {} { return [tool work] }
namespace eval tool {
    proc work {args} { return 1 }
    namespace export wo*
    namespace ensemble create
}
puts [tool work]
