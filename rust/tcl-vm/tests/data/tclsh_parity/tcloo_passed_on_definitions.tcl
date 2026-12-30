# A method keeps the line it was written on when procedures pass its
# definition script on, as tcltest does with a test body.
if {[package vcompare [package present Tcl] 8.6] < 0} {puts "no TclOO or coroutines"; exit}
proc run {body} {uplevel 1 $body}
proc once {args} {
    array set option $args
    uplevel 1 [list run $option(-body)]
}
proc test {name args} {
    puts "$name: [uplevel 1 [list once {*}$args]]"
}
oo::class create C
test class -body {
    oo::define C {
	method one {} {info frame 0}
	method two {
	} {
	    info frame 0
	}
    }
    C create c
    list [dict remove [c one] file cmd] [dict remove [c two] file cmd]
}
test object -body {
    oo::objdefine c {
	method three {} {info frame 0}
    }
    oo::objdefine c method four {} {
	info frame 0
    }
    list [dict remove [c three] file cmd] [dict remove [c four] file cmd]
}
test create -body {
    oo::class create D {
	constructor {} {
	    puts [dict remove [info frame 0] file cmd]
	}
    }
    D create d
}
coroutine worker apply {{} {
    test coroutine -body {
	yield
	oo::define C method five {} {
	    info frame 0
	}
	dict remove [c five] file cmd
    }
}}
test between -body {
    oo::define C method six {} {info frame 0}
    dict remove [c six] file cmd
}
worker
