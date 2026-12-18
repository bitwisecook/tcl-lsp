# tcl-dialect: tcl8.6
proc define {name body} {return $name}
define Foo {
    method m {} {return 1}
}
