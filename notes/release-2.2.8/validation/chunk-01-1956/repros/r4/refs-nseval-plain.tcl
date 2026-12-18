# tcl-dialect: tcl8.6
namespace eval ns {
    oo::class create Foo {
        method m {x} {return $x}
    }
    set o [Foo new]
    $o m 1
}
