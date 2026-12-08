foreach body {
  {upvar 1 ::nosuch::x v; return 1}
  {set v 1; upvar 1 x v; return 1}
  {upvar 1 x v(1); return 1}
  {upvar 1 x ::g; return 1}
  {upvar 1 x v; upvar 1 y v; return 1}
  {upvar 1 {} v; return 1}
  {upvar 2 x v; return 1}
  {upvar 1 x; return 1}
  {global v; upvar 1 x v; return 1}
  {upvar 1 x v; set v 3; return 1}
  {upvar 1 arr(k) v; return 1}
  {upvar #0 x v; return 1}
} {
  proc f {} $body
  set r [catch {f} m]
  puts "$r {$m} :: $body"
}
