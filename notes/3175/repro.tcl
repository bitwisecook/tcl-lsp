package require tool
tool::define Foo {
    option color {default red}
    method m {} {return [my cget color]}
}
Foo create x
puts [x cget color]
