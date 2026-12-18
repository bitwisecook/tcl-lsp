puts "FXMARK 22_2305__ns-eval"
namespace eval foo {
    set z a
    set ::foo::z c
    set w $z
    puts $w
}
