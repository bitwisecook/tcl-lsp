# A numeral in an expression evaluated at run time keeps its spelling for the
# operators and functions that read a string, and only the result of a bare
# operand is converted (#3323).
foreach e {
    {0x10 eq 16} {0x10 eq "0x10"} {1.50 eq 1.5} {010 ne 8} {"0x10" eq 0x10}
    {0x10 == 16} {1.50 == 1.5} {0x10} {1e3} {1.50} {(0x10)} {+0x10} {-0x10}
    {1 ? 1.50 : 0} {1 ? 0x10 : 0} {0 ? 1 : 1e3} {1 ? 0x10 : 1 + 1}
    {0x10 && 1} {!0x10} {0x10 + 0} {1.50 * 1} {0x7fffffffffffffffff + 0}
} {
    puts "$e: [catch {expr $e} result] $result"
}
if {$tcl_version >= 8.5} {
    foreach e {{0x10 in {16 17}} {0x10 ni {0x10}}} {puts "$e: [expr $e]"}
    proc tcl::mathfunc::spelled x {return <$x>}
    foreach e {{spelled(0x10)} {spelled(1.50)} {spelled(0x10 + 0)}} {
        puts "$e: [expr $e]"
    }
} else {
    puts "no list operators"
}
# The same choice compiled, with an operand that keeps its string.
proc chosen {a b} {
    list [expr {$b ? $a : 0}] [expr {$b ? $a : $b + 1}] [expr {$a}]
}
puts [chosen 0x10 1]
proc last {a b} {expr {$b ? $a : 0}}
puts [last 0x10 1]
proc nested {a b} {expr {$b ? $b ? $a : 1 : 2}}
puts [nested 0x10 1]
proc text {b} {expr {$b ? "word" : 0}}
puts [text 1]
