# string index/range/first/last over every kind of character, all index forms
proc show s { set o {}; foreach c [split $s {}] { scan $c %c v; append o "$v," }; return $o }
proc cmp {s specs} {
    foreach i $specs {
        puts "i $i [catch {string index $s $i} r] [show $r]"
        foreach j $specs { puts "r $i $j [catch {string range $s $i $j} r] [show $r]" }
    }
    puts "l [string length $s]"
}
set specs {-1 0 1 2 3 4 5 9 99 end end-1 end-3 end-99 foo 1.5 {}}
if {[info tclversion] >= 8.5} { lappend specs end+1 1+1 3-1 }
foreach s [list "" abc "a\u00e9b\u20acc" [encoding convertfrom utf-8 "a\xf0\x9d\x84\x9eb\xc3\xa9\xf0\x9f\x98\x80z"] "\u00e9" ascii\x00nul] { cmp $s $specs }
puts [string range hello 1 3][string range hello 0 end][string range h\u00e9llo 1 end-1]
set s "plain ascii then \u00e9"; puts [show [string index $s 3]][show [string index $s end]]
# numeric and list values read as characters
set l [list a b c]; puts [string index $l 2]; puts [llength $l]
set n [expr {12*3}]; puts [string index $n 1][string range $n 0 0]; puts [expr {$n+1}]
