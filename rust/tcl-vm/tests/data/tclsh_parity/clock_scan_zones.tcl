# The zone names free-form `clock scan` knows, alone and before `dst`, and
# where its errors point.
foreach z {a b c d e f g h i j k l m n o p q r t u v w x y z gmt ut utc uct wet bst wat at nft nst ndt ast edt adt est cdt cst mdt mst pdt pst ydt yst hdt hst cat ahst nt idlw cet met mewt mest cest swt sst fwt fst eet bt it zp4 zp5 ist zp6 wast wadt jt cct jst kst cast cadt east eadt gst nzt nzst nzdt idle akst akdt dst} {
    puts [list $z [catch {clock scan "2000-06-05 5:00 $z" -gmt 1} r] $r [catch {clock scan "5:00 $z dst" -base 0 -gmt 1} r] $r]
}
foreach s {j foo {5:00 foo} {foo 5} { foo} {  foo  } {1 foo bar} {qq 5:00 j} {5:00 #} {# 5} {5:00 ab}} {
    puts [list $s [catch {clock scan $s -base 0 -gmt 1} r] $r]
}
