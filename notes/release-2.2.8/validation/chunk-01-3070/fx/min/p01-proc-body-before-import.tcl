namespace eval lib {proc format args {return U}; namespace export format}
namespace eval n {
    proc go {} {return [format %b 5]}
    namespace import ::lib::format
    puts [go]
}
