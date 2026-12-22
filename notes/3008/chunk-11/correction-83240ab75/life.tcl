set results {}
proc record {label frame} {
    set file {}
    switch [dict exists $frame file] {
        1 {set file [file tail [dict get $frame file]]}
    }
    lappend ::results [list $label [dict get $frame type] [dict get $frame line] $file]
}
proc run {class} {[$class new] destroy}
oo::class create Direct
oo::define Direct constructor {} \
    {record new [info frame 0]}
oo::define Direct destructor \
    {record end [info frame 0]}
run Direct
oo::class create Block
oo::define Block {
    constructor {} {
        record new [info frame 0]
    }
    destructor {record end [info frame 0]}
}
run Block
oo::class create Aliased
interp alias {} define {} oo::define Aliased
define constructor {} \
    {record new [info frame 0]}
define destructor {record end [info frame 0]}
run Aliased
set body {record new [info frame 0]}
oo::define Aliased destructor $body
define constructor {} $body
run Aliased
set results
