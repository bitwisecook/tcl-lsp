namespace eval lib {
    proc format args {return imported}
    namespace export format
}
namespace eval keep {}
namespace eval n {namespace import ::lib::format}
rename ::lib::format ::keep::format
namespace delete lib
namespace eval n {puts [format %b 5]}
