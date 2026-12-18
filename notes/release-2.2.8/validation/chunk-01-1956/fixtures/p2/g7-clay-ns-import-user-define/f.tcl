# tcl-dialect: tcl8.6
namespace eval u {
    proc define {n b} {return $n}
    namespace export define
}
namespace import u::define
define Foo {
    method m {} {return 1}
}
