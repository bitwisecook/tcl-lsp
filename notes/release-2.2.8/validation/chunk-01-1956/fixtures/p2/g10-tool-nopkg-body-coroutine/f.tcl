# tcl-dialect: tcl8.6
tool::define Foo {
    coroutine co {} {yield 1}
}
