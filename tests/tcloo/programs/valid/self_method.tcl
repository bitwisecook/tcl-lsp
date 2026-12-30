oo::class create C {
    self method make {args} {my new {*}$args}
    self {
        method two {} {list [my new] [my new]}
        export two
    }
    method q {} {return q}
}
set o [C make]; puts [$o q]; puts [llength [C two]]
