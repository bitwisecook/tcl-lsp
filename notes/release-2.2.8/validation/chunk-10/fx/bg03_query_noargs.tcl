# interp bgerror with no handler argument, in parent and child, wrong args
interp create c
foreach s {
  {interp bgerror {}}
  {interp bgerror c}
  {c eval {interp bgerror {}}}
  {c bgerror}
  {c bgerror foo}
  {c bgerror}
  {interp bgerror}
  {interp bgerror {} a b}
  {interp bgerror nosuch}
  {c eval {interp bgerror {} x y z}}
  {interp bgerror c}
} {
  set code [catch $s r]
  puts [list $s $code $r]
}
