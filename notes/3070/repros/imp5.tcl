namespace eval lib {
    proc format args {return imported}
    namespace export format
}
namespace eval n {namespace import ::lib::format}
namespace eval n {namespace forget ::lib::format}
namespace eval n {puts [catch {format %b 5}]} ;# BUILTIN
