# Where `info frame` places quoted scripts and scripts that a procedure passes
# on, in a file (#3008).
if {[info tclversion] < 8.5 || [info script] eq ""} {puts none; exit}

proc where {label frame} {
    puts "$label [dict get $frame type] [dict get $frame line] [dict exists $frame file]"
}
if 1 "
    where if \[info frame 0\]"
eval "

    where eval \[info frame 0\]
    if 1 {
        where nested \[info frame 0\]
    }"
eval {
    uplevel 0 {
        where uplevel [info frame 0]
    }
}
proc run {script} {
    eval $script
}
proc pass {} {
    run {
        where passed [info frame 0]
    }
    eval "
        where procedure \[info frame 0\]"
}
pass
run {
    where given [info frame 0]
}
