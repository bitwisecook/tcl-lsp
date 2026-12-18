# tcl-dialect: tcl8.6
oo::class create Foo {
    method f {args} {next {*}$args}
    filter f
    method m {} {return 1}
}
