### elseif_word_sub
proc p {} {set x 0; if {[incr x] == 5} {puts a} elseif $x {puts yes} else {puts no}}
p
### elseif_word_sub2
proc f {} {return 0}
proc p {} {set x 0; if {[set x 1] == 5} {puts a} elseif $x==1 {puts yes} else {puts no}}
p
### elseif_word_sub3
proc p {a} {set x 0; if {$a && [set x 1] == 5} {puts a} elseif $x {puts yes} else {puts no}}
p 1
p 0
### strlen_semi
proc p {a} {if {[string length $a;] == 0} {return e}; return f}
puts [p {}][p b]
### strlen_semi2
proc p {a} {if {[string length $a ;] == 0} {return e}; return f}
puts [p {}][p b]
### strlen_nl
proc p {a} {if {[string length $a
] == 0} {return e}; return f}
puts [p {}][p b]
### strlen_comment
proc p {a} {if {[string length $a
# hi
] == 0} {return e}; return f}
puts [p {}][p b]
### strlen_leadcomment
proc p {a} {if {[# c
string length $a] == 0} {return e}; return f}
puts [p {}][p b]
### strlen_contline
proc p {a} {if {[string length $a \
] == 0} {return e}; return f}
puts [p {}][p b]
### strlen_braced
proc p {a} {if {[string length {$a}] == 0} {return e}; if {[string length "$a"] == 0} {return g}; if {[string length "[set a]"] == 0} {return g}; return f}
puts [p {}][p b]
### strlen_arr
proc p {a} {set b($a) 1; if {[string length $b($a)] == 0} {return e}; if {[string length $b([set a])] == 0} {return g}; return f}
puts [p {}][p b]
### strlen_num
proc p {a} {if {[string length 0] == 0} {return e}; if {[string length "0"] != 0} {return g}; return f}
puts [p {}][p b]
### div_and
proc p {} {set r {}; foreach y {1 0} {lappend r [catch {expr {(1/$y) && 0}} m] $m}; return $r}
puts [p]
### div_and2
proc p {y} {incr y 0; if {(1/$y) && 0} {return a}; return b}
puts [catch {p 0} m]:$m
### mod_or
proc p {y} {incr y 0; if {(1%$y) || 1} {return a}; return b}
puts [catch {p 0} m]:$m
### shift_and
proc p {y} {incr y 0; if {(1<<$y) && 0} {return a}; return b}
puts [catch {p -1} m]:$m
### pow_and
proc p {y} {incr y 0; if {(0**$y) && 0} {return a}; return b}
puts [catch {p -1} m]:$m
### cmd_and
proc f {} {puts hi; return a}
proc p {} {if {[llength [f]] && 0} {return a}; return b}
puts [p]
### cmd_and2
proc p {} {set i 0; if {[incr i] && 0} {return a}; if {[incr i] || 1} {puts x}; return $i}
puts [p]
### cmd_and3
proc p {} {set i 0; if {[incr i] == 1 && 0} {return a}; return $i}
puts [p]
### cmd_and4
proc p {} {set i 0; set r [expr {[string length [incr i]] && 0}]; return $i$r}
puts [p]
### cmd_mul
proc p {} {set i 0; set r [expr {[incr i] * 0}]; return $i$r}
puts [p]
### unset_and
proc p {} {if {[string length $a] && 0} {return a}; return b}
puts [catch p m]:$m
### unset_and2
proc p {} {set a 5; unset a; if {$a && 0} {return a}; return b}
puts [catch p m]:$m
### unset_and3
proc p {c} {if {$c} {set a 5}; if {$a && 0} {return a}; return b}
puts [catch {p 0} m]:$m
### unset_and4
proc p {c} {if {$c} {set a 5}; if {$a == 5 || 1} {return a}; return b}
puts [catch {p 0} m]:$m
### str_cmp_and
proc p {} {if {"a" == "b" && 0} {return a}; return b}
puts [catch p m]:$m
### tern_spell
proc p {y} {foreach x {0x10 010} {puts [expr {($y ? $x + 0 : 3) eq "16"}]; puts [expr {($y ? $x + 0 : 3)}]; puts [expr {$x + 0}]; puts [expr {$x * 1}]}}
p 1
### tern_spell2
proc p {y} {foreach x {0x10 010} {set r [expr {($y ? $x + 0 : 3) eq "16"}]; puts $r; set r [expr {$x - 0}]; puts $r; if {($x | 0) eq "16"} {puts eq}; if {($x << 0) eq "16"} {puts eq}; if {-(-$x) eq "16"} {puts eq};if {~(~$x) eq "16"} {puts eq};if {(1 ? $x+0 : 1) eq "16"} {puts eq}}}
p 1
### incr_spell
proc p {} {set x 0x10; set r [expr {$x + 0}]; puts $r; puts [expr {$x+0}]; puts "[expr {$x+0}]"; if {$x + 0 eq "16"} {puts y}}
p
### in_spell
proc p {y} {foreach x {0x10 010} {if {$x + 0 in {16 8}} {puts eq}; if {$x + 0 ni {16 8}} {puts ne}}}
if {$tcl_version > 8.4} {p 1}
### func_spell
proc p {} {foreach x {0x10 010} {puts [expr {[string length [expr {$x + 0}]]}]}}
p
### bignot
proc p {} {foreach x {3 0} {puts [expr {!!$x}]; puts [expr {!(!$x)}]; puts [expr {$x && 1}];puts [expr {1 && $x}];puts [expr {0 || $x}]; puts [expr {$x || 5}]; puts [expr {-1 || $x}]; puts [expr {$x && 5}]}}
p
### dollar_cmd
proc p {} {set 3 q; puts "$[string length abc]"}
p
### dollar_cmd2
proc p {} {set a zz; puts "$[string range abc 0 0]"}
p
### esc_cmd
puts "\x4[string length abc]"
### esc_cmd2
proc p {} {puts "\4[string length abc]"; puts "\u004[string length abc]"}
p
### esc_cmd3
proc p {} {puts "$:[string length abc]"; puts "$:[string length abc]:"}
p
### esc_expr
proc p {} {puts "\x4[expr {1+2}]"; puts "$[expr {1+2}]"}
p
### esc_expr2
proc p {} {set a 3; puts \x4[expr {1+2}]; puts $[expr {1+2}]; puts \x4$a; puts $$a; puts \x4${a}}
p
### mid_cmd
proc p {} {puts "a[string range "x\$y" 0 1]b"; puts "a[string range {x[y]} 0 3]b"}
p
