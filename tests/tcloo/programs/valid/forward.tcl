oo::class create C {
    forward up string toupper
    forward add ::tcl::mathop::+ 1
    forward me my priv
    method Priv {} {return p}
    method priv {x} {return $x[my Priv]}
}
set o [C new]
puts [$o up abc][$o add 2][$o me 9]
