# tcl-dialect: tcl8.6
oo::class create Mx {
    method mxm {} {return 1}
}
oo::class create Foo {
    mixin Mx
    method m {} {return [my mxm]}
}
