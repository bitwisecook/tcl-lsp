S=/tmp/claude-0/s/431848719114/scratchpad; cd $S
while IFS= read -r l; do printf 'proc pure {a b} {string compare $a $b}\nproc p {} {set n 1; %s; set n 5; puts $n}\np\n' "$l" > nx/h.tcl; echo "$(bin/$1 opt --profile full --dialect tcl8.6 nx/h.tcl | grep -c 'set n 1') $l"; done <<'X'
puts [lsort -command pure {b a}]
puts [apply {{a} {expr {$a + 1}}} 2]
puts [eval {pure a b}]
puts [uplevel #0 {set other 1}]
apply {{a} {puts $a}} 2
puts [catch {pure a b} m]
puts [lsort -command $c {b a}]
X
