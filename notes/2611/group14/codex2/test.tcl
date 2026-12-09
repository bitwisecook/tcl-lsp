namespace eval tool {
    proc work {} { return 1 }
    namespace export wo*
    namespace ensemble create
}
proc tool::main {} { namespace export *; tool work }
namespace eval tool { namespace export -clear wo* }
puts [tool::main]
