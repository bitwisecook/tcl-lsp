proc gen {} {yield; while 1 {yield fromcoro}}
namespace eval q {
    coroutine pid ::gen
    proc show {} {puts [pid]}
    show
}
proc gen2 {args} {set a [yield]; while 1 {set a [yield "coro:$a"]}}
coroutine llength gen2
puts [llength abc]
