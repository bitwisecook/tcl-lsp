# The array and key an unset trace names for an element the release divides as
# it compiles the word, or once the word is built.
set n 0
proc t {body} {
  global n
  proc p$n {} $body
  puts "$n: [catch p$n r]:$r"
  incr n
}
proc tr {args} {puts "  trace: [lrange $args 0 end-1]"}
foreach body {
  {set k K; set ::a(K) 1; trace add variable ::a unset tr; unset ::a($k)}
  {set k K; set ::a(K) 1; trace add variable ::a unset tr; unset ::a\($k)}
  {set k K; set ::a(K) 1; trace add variable ::a unset tr; unset ::a($k\)}
  {set k K; set ::a(K) 1; trace add variable ::a unset tr; unset ::a(\x4b)}
  {set k K; set ::a(K) 1; trace add variable ::a unset tr; unset ::a\(K)}
  {set k K; set ::a(K) 1; trace add variable ::a unset tr; unset ::a(K\)}
  {set k K; set ::a(K) 1; trace add variable ::a unset tr; set x [unset ::a\($k)]}
  {set k K; set ::a(K) 1; trace add variable ::a unset tr; set x [unset "::a($k\x4b K)"]}
  {set k K; set ::a(K) 1; trace add variable ::a unset tr; unset ::a\(K)}
} {catch {unset ::a}; t $body}
