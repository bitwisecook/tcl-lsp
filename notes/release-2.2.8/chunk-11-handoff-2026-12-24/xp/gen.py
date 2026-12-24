import json
S='/tmp/claude-0/s/431848719114/scratchpad/xp/'
uses={'expr':'puts [expr $c]','exprplus':'puts [expr $c + 1]','exprq':'puts [expr "$c"]','exprstmt':'expr $c','set':'set r [expr $c]; puts $r','if':'if $c {puts y} else {puts n}','ifq':'if "$c" {puts y}',
'ifelse':'if 0 {} elseif $c {puts y}','while':'while $c {break}','whilew':'puts [while $c {break}]','for':'for {} $c {} {break}','forstep':'set k 0; for {} {$k<1} {incr k} {puts [expr $c]}','nested':'if {[expr $c]} {puts y}',
'ret':'return [expr $c]','catch':'puts [catch {expr $c} m]; puts $m','idx':'puts [string repeat a [expr $c]]','incr':'set j 1; incr j [expr $c]; puts $j','two':'puts [expr $c][expr $c]','sw':'switch [expr $c] {1 {puts one} default {puts d}}'}
texts={'rd':'{$n==1}','rdp':'{$n}','wr':'{[incr n]}','wrs':'{[set n 1]}','unset':'{[unset n; expr 1]}','ex':'{[info exists n]}','num':'1','plain':'{1==1}'}
P={}
for u,ut in uses.items():
  for t,tt in texts.items():
    for h in ('const','param','elem','copy','list'):
      set_={'const':f'set c {tt}; ','param':'','elem':f'set a(k) {tt}; ','copy':f'set b {tt}; set c $b; ','list':f'foreach c [list {tt}] break; '}[h]
      use=ut.replace('$c','$a(k)') if h=='elem' else ut
      pr,call=('c',tt) if h=='param' else ('','')
      for a,after in (('over','set n 5; puts $n'),('read','puts [catch {set n}]; puts "<$n>"' if t!='unset' else 'puts [info exists n]'),('none','')):
        P[f'{u}/{t}/{h}/{a}']=f'proc p {{{pr}}} {{set n 1; {set_}{use}; {after}}}\nputs [catch {{p {call}}} r]\nputs $r\n'
  for t,tt in texts.items():
    P[f'{u}/{t}/top/over']=f'set n 1\nset c {tt}\n{ut.replace("return","puts")}\nset n 5\nputs $n\n'
# O125: used only in a branch
for t,tt in texts.items():
  for f in ('if $c {puts $n}','if $c {puts $n} else {puts z}','if 1 {if $c {puts $n}}','while $c {puts $n; break}'):
    P[f'sink/{t}/{f}']=f'proc p {{c}} {{set n 1; {f}}}\nputs [catch {{p {tt}}} r]\nputs $r\n'
json.dump(P,open(S+'p.json','w')); print(len(P))
