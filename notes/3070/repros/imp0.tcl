namespace eval lib {
    proc format args {return imported}
    namespace export format
}
namespace eval n {
    namespace import ::lib::format
    puts [format %b 5]
}
puts [catch {format %b 5}] ;# BUILTIN
namespace eval m {puts [catch {format %b 5}]} ;# BUILTIN
