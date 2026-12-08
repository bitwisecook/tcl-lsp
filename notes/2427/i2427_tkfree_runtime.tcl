# Tk-free analogue of #2427: `.user` is defined by a later command, like `entry .user`.
proc read_input {} {
    set value [.user get]
    eval $value
}
set rc [catch {read_input} msg]
puts "first $rc [list $msg]"
proc .user {args} { return {puts "eval reached"} }
read_input
