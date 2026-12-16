namespace eval lib {
    proc format args {return imported}
    namespace export format
}
namespace eval lib {namespace export -clear}
namespace eval n {namespace import ::lib::format}
namespace eval n {puts [catch {format %b 5}]} ;# BUILTIN
