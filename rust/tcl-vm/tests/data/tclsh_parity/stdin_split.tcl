# Commands that span lines, each run once complete.
proc show args {puts [list $args]}
set word {a b}
set pair(k) v
show [list {a
b}] after
show $pair([string trim k
]) "x
y"
show a{ b
show {a
{b} c}
show "[list {b
c}]"
# a comment {
show ${word} \
    continued
show done
