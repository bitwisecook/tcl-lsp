namespace eval lib {proc greet {} {return hi}; proc format args {return U}; namespace export greet format}
namespace eval n {
    namespace import ::lib::greet ::lib::format
    puts [greet]
    puts [format %b 5]
}
