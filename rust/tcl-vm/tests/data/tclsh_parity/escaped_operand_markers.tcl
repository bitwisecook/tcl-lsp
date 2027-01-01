# A `$` or `[` that an escape writes in a quoted `expr` operand is text (#3267).
set forms {{"\x24\x7ba\x7d"} {"\x24{a}"} {"x\x24{a}"} {"\44{a}"} {"\u0024{a}"} {"\x5bset a\x5d"} {"\133set a]"} {"\$\x7ba\x7d"} {"\[set a]"} {"\x24{a}$a"} {"[set a]\x5bset a\x5d"} {"\x24{a}" eq "VAL"} {1?"\x24{a}":2} {$a eq "\x24{a}"} {"\x24{nope}"} {"\x24\x7b"} {"\x5b"} {"\x7ba\x7d"} {[string length "\x24{a}"]} {"$a" eq "\x5bset a]"}}
foreach f $forms {
    set a VAL
    set c [catch {expr $f} direct]
    proc p {} "set a VAL; return \[expr {$f}\]"
    proc q {} "set a VAL; set y \[expr {$f}\]; list \$y"
    proc r {} "set a VAL; string length \[expr {$f}\]"
    catch p r1; catch q r2; catch r r3
    puts "$f => $direct | $r1 | $r2 | $r3"
}
proc s {} {set a VAL; if {"\x24{a}" eq "VAL"} {return substituted}; return text}; puts [s]
proc t {} {set a VAL; set n 0; while {"\x5bset a\x5d" eq "VAL" && $n < 2} {incr n}; return $n}; puts [t]
