namespace eval lib {
    proc format args {return imported}
    namespace export format
}
namespace eval n {namespace import ::lib::format}
namespace eval other {interp alias {} ::other::format {} ::format; namespace export format}
namespace eval lib {namespace import -force ::other::format}
namespace eval n {puts [catch {format %b 5}]} ;# BUILTIN
