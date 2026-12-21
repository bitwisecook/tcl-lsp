if {[llength [info commands ::oo::class]] == 0} {puts legacy; return}
oo::class create C
interp alias {} def {} oo::define C
def method literal {} {return [info frame 0]}
set body {return [info frame 0]}
def method dynamic {} $body
C create o
foreach method {literal dynamic} {
    set frame [o $method]
    puts [list $method [dict get $frame type] [dict get $frame line] [dict exists $frame file]]
}
