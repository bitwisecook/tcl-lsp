oo::class create C {method a {} {return a}}
set o [C new]
oo::objdefine $o method e {x} {return e$x}
oo::objdefine $o {
    variable q
    method f {} {set q 7; return [my a]$q}
    forward g my e
    export f
}
puts [$o e 1][$o f][$o g 2]
oo::objdefine $o deletemethod e
