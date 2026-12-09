namespace eval tool {
    proc job {} { return 1 }
    namespace export wo*
    namespace ensemble create
}
proc tool::main {} { namespace export *; tool job }
namespace eval tool { namespace export -clear wo* }
puts [tool::main]
