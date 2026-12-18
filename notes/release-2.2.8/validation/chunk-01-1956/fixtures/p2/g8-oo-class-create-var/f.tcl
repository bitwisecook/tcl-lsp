# tcl-dialect: tcl8.6
oo::class create Foo {
    variable v
    method m {} {return $v}
    method n {} {set v 1}
}
