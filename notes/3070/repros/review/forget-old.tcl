namespace eval lib {
    proc format args {return imported}
    namespace export format
}
namespace eval keep {}
namespace eval n {namespace import ::lib::format}
rename ::lib::format ::keep::format
namespace eval n {namespace forget ::lib::format}
namespace eval n {puts [format %b 5]}
