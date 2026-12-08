proc show {script} {
    set ::errorCode NONE
    set code [catch {uplevel #0 $script} result]
    puts "$code <$result> <$::errorCode>"
}
proc mk {} {upvar #0 ghost g}
mk
show {set ghost}
namespace eval n {variable x}
show {set n::x}
show {namespace eval n {set x}}
trace add variable tr write {list}
show {set tr}
proc keep {} {upvar #0 held h; show {set held}; show {unset held}}
keep
set gone 1; unset gone
show {set gone}
array set ar {k 1}; unset ar(k)
show {set ar(k)}
proc lk {} {global lg; show {set lg}; set lg}
show lk
