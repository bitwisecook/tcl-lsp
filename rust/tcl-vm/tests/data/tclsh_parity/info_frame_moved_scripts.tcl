# `info frame` of scripts that a lambda, a trim or an alias passes on (#3008).
if {[catch {info frame}]} {
    puts "no info frame"
    exit
}
proc at {frame} {
    array set of $frame
    puts "$of(type) $of(line) [info exists of(file)] [info exists of(level)]"
}
proc trimmed {script} {eval [string trim $script]}
trimmed {at [info frame 0]}
trimmed { at [info frame 0] }
proc kept {script} {
    set script [string trimright $script]
    eval $script
}
kept {at [info frame 0]}
apply {script {eval $script}} {at [info frame 0]}
set lambda {{script n} {
    at [info frame 0]
    eval $script
}}
apply $lambda {at [info frame 0]} 1
proc nested {script} {apply {script {uplevel 1 $script}} $script}
nested {
    at [info frame 0]
}

if {[info tclversion] < 8.6} exit
oo::class create C
interp alias {} defineC {} oo::define C
interp alias {} define {} oo::define
interp alias {} objdefine {} oo::objdefine
defineC {
    at [info frame 0]
    method a {} {at [info frame 0]}
}
define C {
    at [info frame 0]
    method b {} {at [info frame 0]}
}
oo::define C {
    self {
        at [info frame 0]
        method s {} {at [info frame 0]}
    }
    method c {} {
        set x \
            1
        at [info frame 0]
    }
}
defineC method d {} {
    at [info frame 0]
}
C create c
objdefine c {
    at [info frame 0]
    method e {} {at [info frame 0]}
}
foreach name {a b c d e} {
    puts $name
    c $name
}
C s
proc wrap {script} {uplevel 1 [list oo::define C $script]}
wrap {
    at [info frame 0]
    method w {} {at [info frame 0]}
}
c w
