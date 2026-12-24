# `string index` and `string range` in the release's character units: text of
# one, two, three and four byte characters, and every form of index.
proc units {s} {
    set out {}
    foreach c [split $s {}] {
        scan $c %c value
        lappend out $value
    }
    return $out
}
set specs {-1 0 2 5 99 end end-3 foo}
if {[info tclversion] >= 8.5} {
    lappend specs end+1
}
foreach s [list {} "a\u00e9b\u20acc" \
        [encoding convertfrom utf-8 "a\xf0\x9d\x84\x9eb\xc3\xa9\xf0\x9f\x98\x80z"]] {
    puts "length [string length $s]"
    foreach first $specs {
        puts [list index $first [catch {string index $s $first} r] [units $r]]
        foreach last {2 end-1} {
            puts [list range $first $last [catch {string range $s $first $last} r] [units $r]]
        }
    }
}
set tail "plain text and \u00e9"
puts [list [string index $tail 3] [units [string index $tail end]] [string range $tail 2 5]]
