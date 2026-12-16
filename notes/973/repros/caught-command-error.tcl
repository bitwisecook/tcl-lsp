namespace eval n {}
rename ::format ::n::builtin_format
namespace eval n {
    puts [builtin_format %d 7]
    proc ::n::builtin_format args {return local}
    puts [builtin_format %b 5]
    rename ::n::builtin_format {}
    puts [catch {builtin_format %d 7} reason]
    puts $reason
}
proc ::format args {return replacement}
puts [format %b 5]
