# The first power of an integer is the operand as it was written (#3323).
foreach e {
    {010 ** 1} {0x10 ** 1} {0x7fffffffffffffffff ** 1} {" 7 " ** 1}
    {007 ** 01} {00 ** 1} {-0x5 ** 1} {(0x10 ** 1) + 0} {0x10 ** 1.0}
    {0x10 ** 2} {01 ** 7} {1.50 ** 1} {abc ** 1} {sin ** 1} {1 + abc ** 1}
    {1 ? 0x10 ** 1 : 0} {1 ? 0x10 ** 1 : 1 + 1} {(0x10 ** 1) ** 1}
    {0 || 0x10 ** 1} {abs(0x10 ** 1)} {+(0x10 ** 1)}
} {
    if {[catch {expr $e} result]} {
        set result [lindex [split $result \n] 0]
    }
    puts "$e: $result"
}
proc variable {a b} {expr "\$a [string repeat * 2] \$b"}
foreach {a b} {0x10 1 0x10 01 0x10 2} {
    puts "variable $a $b: [catch {variable $a $b} result] [string length $result]"
}
proc literal {} {catch {expr {0x10 ** 1}} result; set result}
proc chosen {a b} {
    list [expr {$b ? $a ** $b : 0}] [expr {$b ? $a ** $b : $b + 1}]
}
if {$tcl_version >= 8.5} {
    puts "literal [literal]"
    puts "chosen [chosen 0x10 1] [chosen 0x10 2]"
    puts "command [tcl::mathop::** 0x10 1] [tcl::mathop::** 0x10] [tcl::mathop::** 0x10 1 1]"
} else {
    puts "no power operator"
}
