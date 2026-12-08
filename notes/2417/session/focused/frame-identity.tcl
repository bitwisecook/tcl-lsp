puts [list script [dict exists [info frame 0] proc] [info level]]
proc ::top {} {
    puts [list global [dict get [info frame 0] proc] [info level]]
}
namespace eval ::stats {
    proc top {} {
        puts [list namespace [dict get [info frame 0] proc] [info level]]
    }
}
::top
::stats::top
