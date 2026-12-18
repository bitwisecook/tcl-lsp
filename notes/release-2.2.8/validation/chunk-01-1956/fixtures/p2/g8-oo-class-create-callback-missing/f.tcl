# tcl-dialect: tcl8.6
oo::class create Foo {
    method run {} {after 0 [namespace code [list my nosuch]]}
}
