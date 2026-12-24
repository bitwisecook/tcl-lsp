# A script passed as a literal argument keeps its source location for as long
# as the call that received it is active.
switch [catch {info frame}] {
    1 {
        rename info builtin_info
        proc info {args} {return legacy}
        proc place {tag frame} {puts "$tag $frame"}
    }
    default {
        proc place {tag frame} {
            set found {}
            foreach key {type line} {lappend found [dict get $frame $key]}
            puts "$tag $found [dict exists $frame file]"
        }
    }
}
proc runner {b} {eval $b}
place eval [runner {info frame 0}]
proc outer {b} {runner $b}
place nested-call [outer {info frame 0}]
proc up {b} {uplevel 1 $b}
place uplevel [up {info frame 0}]
proc top {b} {uplevel #0 $b}
place uplevel-0 [top {info frame 0}]
proc space {b} {namespace eval :: $b}
place namespace-eval [space {info frame 0}]
proc copied {b} {set c $b; eval $c}
place copied [copied {info frame 0}]
proc listed {args} {eval [lindex $args 0]}
place args [listed {info frame 0}]
proc inlined {b} {eval {eval $b}}
place nested-eval [inlined {info frame 0}]
place later-line [runner {
    info frame 0
}]
proc second {a b} {eval $b}
interp alias {} direct {} runner
place alias [direct {info frame 0}]
interp alias {} prefixed {} second x
place alias-prefix [prefixed {info frame 0}]

# Equal text that is not the argument has no location.
set held {info frame 0}
place variable [runner $held]
proc rebuilt {b} {set c "info fr"; append c "ame 0"; eval $c}
place rebuilt [rebuilt {info frame 0}]
proc fallback {{b {info frame 0}}} {eval $b}
place default [fallback]

# Nor does the argument once its call has returned.
proc store {b} {set ::stored $b}
store {info frame 0}
proc later {} {eval $::stored}
place returned [later]
