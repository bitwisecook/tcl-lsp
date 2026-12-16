namespace eval lib {
    proc format args {return imported}
    namespace export format
}
namespace eval n {namespace import ::lib::*}
namespace eval n {puts [format %b 5]}
