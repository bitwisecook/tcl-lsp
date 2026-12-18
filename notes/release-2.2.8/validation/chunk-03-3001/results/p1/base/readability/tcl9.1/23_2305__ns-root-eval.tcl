puts "FXMARK 23_2305__ns-root-eval"
namespace eval :: {
    set z a
    set ::z c
    set w $z
    puts $w
}
