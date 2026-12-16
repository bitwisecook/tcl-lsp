namespace eval lib {
    proc format args {return imported}
    namespace export format
}
namespace eval n {namespace import ::lib::format}
namespace delete lib
namespace eval n {puts [catch {format %b 5}]} ;# BUILTIN
