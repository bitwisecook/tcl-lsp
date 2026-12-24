# `binary` checks its fields before converting, and packs NaN operands with
# their payload; `C` is a scan field of 9.0.
proc t {s} {puts "$s => [catch {uplevel #0 $s} m] [string range $m 0 90]"}
t {binary format c {0x50 0x51}}
t {binary format s {0x50 0x51}}
t {binary format i {0x50 0x51}}
t {binary format f {0x50 0x51}}
t {binary format w {0x50 0x51}}
t {binary format d {0x50 0x51}}
t {binary format c {a {b c}}}
t {binary format c1 {a b c}}
t {binary format c3 {1 2}}
t {binary format ax*a "y" "z"}
t {binary format x*}
t {binary format X}
t {list [binary scan "abc def \x00  " C* arg1] $arg1}
t {list [binary scan "abc def \x00ghi" C* arg1] $arg1}
t {list [binary scan "abc def   " C arg1] $arg1}
t {list [binary scan "abc" C5 arg1] $arg1}
t {binary format C a}
foreach f {i I n r R f q Q w W m d c s S t a A b B h H @ x X c* a* C} {t "binary scan abc $f"}
t {binary scan abc i}
t {binary format f NaN}
t {binary encode hex [binary format q NaN]}
t {binary encode hex [binary format r 3.402823476e38]}
t {binary encode hex [binary format R -3.402823476e38]}
t {binary encode hex [binary format R 3.4028235e38]}
t {binary encode hex [binary format R 3.4028235677973366e38]}
t {binary encode hex [binary format R 3.402823567797337e38]}
t {binary encode hex [binary format R 1e39]}
t {binary encode hex [binary format R -Inf]}
t {binary scan [binary format H* 7ff8000000000000] Q d; set d}
t {binary scan [binary format H* fff8000000000000] Q d; set d}
t {binary scan [binary format H* 7ff0000000000001] Q d; set d}
t {binary scan [binary format H* 7fffffffffffffff] Q d; set d}
t {binary scan [binary format H* 7fc00000] R d; set d}
t {binary scan [binary format H* 7f800001] R d; set d}
t {binary encode hex [binary format Q NaN(123)]}
t {binary encode hex [binary format Q -NaN(7ffffffffffff)]}
t {binary encode hex [binary format R NaN(123456789)]}
t {expr NaN(123)}
t {expr {-NaN(12)}}
