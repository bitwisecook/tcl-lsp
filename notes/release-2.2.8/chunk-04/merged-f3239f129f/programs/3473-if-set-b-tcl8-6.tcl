proc p {} {
gets stdin a
if {[set b $a] ne {}} {eval $b}
}
p
