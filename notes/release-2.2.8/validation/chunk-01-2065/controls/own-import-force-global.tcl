namespace eval lib {
    proc format args {return imported}
    namespace export format
}
namespace import -force ::lib::format
puts [format %b 5]
namespace eval m {puts [format %b 6]}
