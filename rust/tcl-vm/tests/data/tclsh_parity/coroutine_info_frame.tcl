# The `info frame` levels around a coroutine and inside it (#3008).
if {[info tclversion] < 8.6} {puts none; exit}

proc body {} {
    puts "start [info frame] [info level]"
    yield
    puts "resumed [info frame] [info level]"
    puts [dict get [info frame -1] cmd]
    yield
    inner
    puts "back [info frame]"
}
proc inner {} {
    puts "inner [info frame]"
    yield
    puts "inner [info frame]"
}
proc resume {} {
    co
}
puts "outside [info frame]"
coroutine co body
co
resume
resume
puts "outside [info frame]"

proc outer {} {
    coroutine nested body
    puts "outer [info frame]"
    nested
    yield
    nested
    nested
}
coroutine around outer
around

coroutine lambda apply {{} {
    set frame [info frame 0]
    puts "[dict get $frame type] [dict get $frame line] [dict exists $frame file]"
    yield
    puts [dict get [info frame 0] type]
}}
lambda
apply {{} {
    puts [dict get [info frame 0] line]
}}
