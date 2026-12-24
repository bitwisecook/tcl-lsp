import m
w=lambda e,b:f'when {e} {{\n    {b}\n}}\n'
CA='CLIENT_ACCEPTED';H='HTTP_REQUEST';R='HTTP_RESPONSE'
L=[]
def c(k,t,l=1):L.append(((k,'','x',l),t))
for i in ['incr n; log local0. $n','append n x; log local0. $n','lappend n x; log local0. $n','if {![info exists n]} { set n 0 }; incr n; log local0. $n','if {![info exists n]} { set n 0 }; incr n; if {$n > 5} { reject }',
 'if {[info exists n]} { log local0. again } else { set n 1 }','if {[HTTP::host] eq "a"} { set n 1 }; if {[info exists n]} { log local0. $n }','if {[HTTP::host] eq "a"} { set n 1 } else { unset n }; log local0. x',
 'catch { log local0. $n }; set n 1','log local0. [array size n]; set n(a) 1','if {[array exists n]} { log local0. y }; set n(a) 1','lappend n [HTTP::uri]; if {[llength $n] > 3} { reject }','set n [expr {[info exists n] ? $n + 1 : 1}]',
 'if {[catch {incr n}]} { set n 0 }','if {[info exists n]} { unset n; reject }; set n 1','foreach q {1 2} { if {$q == 2} { log local0. $n }; set n $q }','while {[incr i] < 5} { log local0. $i }','if {[catch {expr {$n + 1}} n]} { set n 0 }','switch [info exists n] { 1 { reject } }; set n 1','set n 1; HTTP::collect 5','if {[info exists n] && $n} { event disable all }; set n 1','eval {if {[info exists n]} { reject }}; set n 1','if {[info exists ::g]} { reject }; set ::g 1','if {[info exists static::g]} { reject }; set static::g 1','log local0. "[incr n]"','if {[incr n] > 5} { reject }','set last $n; set n 5; log local0. $last']:
    c('selfH '+i,w(H,i)); 
for i in ['if {[info exists static::g]} { reject }; set static::g 1','if {[info exists ::g]} { reject }; set ::g 1','if {[catch {log local0. $static::g}]} { log local0. n }; set static::g 1','log local0. $static::g; set static::g 1','incr static::g; log local0. $static::g']: c('selfCA '+i,w(CA,i))
c('static HR later>CA',w(CA,'if {[info exists static::g]} { reject }')+w(H,'set static::g 1'))
c('static HR later>CA read',w(CA,'log local0. $static::g')+w(H,'set static::g 1'))
for t in ['set v a; after 10 { log local0. $v }; set v b','set v a; if {[catch {after 10 { log local0. $v }}]} { reject }; set v b','while {[catch {after 10 { log local0. $v }}]} { break }; set v b','if {[after 10 { log local0. $v }] eq "x"} { reject }; set v b','return [catch {after 10 { log local0. $v }}]','switch [catch {after 10 { log local0. $v }}] { 1 { reject } }','set id [after 10 { log local0. $v }]; set v b','after 10 { after 10 { log local0. $v } }; set v b','after 10 "log local0. \\$v"; set v b','after 10 [list log local0. $v]; set v b','after 10 { set v z }; log local0. hi','after 10 { if {$v} { log local0. y } }; set v 1','after 10 { call p v }; set v 1','after 10 { set q [set v] }; set v 1','set s { log local0. $v }; after 10 $s; set v 1','after 10 { log local0. $static::t }; set static::t 1','foreach q {1 2} { after 10 { log local0. $q } }','set v a; after 10 { log local0. $v; set v c }; log local0. $v','if {[catch {after 10 { log local0. $v }} e]} { log local0. $e }','return [after 10 { log local0. $v }]','if {[HTTP::host] eq "a"} { after 10 { log local0. $v } }']:
    c('tim '+t,w(CA,'set v a1')+w(H,t))
    c('timself '+t,w(CA,t))
# renegotiation
c('reneg',w('CLIENTSSL_HANDSHAKE','if {[info exists col]} { HTTP::release }')+w(H,'set col 1; HTTP::collect; SSL::renegotiate'))
c('reneg cert',w('CLIENTSSL_CLIENTCERT','if {$col == 1} { HTTP::release }')+w(H,'set col 1; HTTP::collect; SSL::renegotiate'))
c('acc',w('ACCESS_SESSION_STARTED','log local0. $col')+w(H,'set col 1'))
c('acc2',w('ACCESS_POLICY_AGENT_EVENT','log local0. $col')+w(H,'set col 1'))
# shared unset
c('unset seen',w(CA,'set v 1')+w(H,'if {[info exists v]} { unset v; log local0. first }'))
c('unset other',w(CA,'set v 1')+w(H,'if {[info exists v]} { log local0. y }')+w(R,'unset v'))
c('unset -nocomplain',w(H,'if {[info exists v]} { log local0. y }; set v 1')+w(R,'unset -nocomplain v'))
c('debug flag',w(CA,'set debug 0')+w(H,'if {$debug} { log local0. x }'))
c('debug flag nested',w(CA,'set debug 0')+w(H,'if {[catch {if {$debug} { log local0. x }}]} { reject }'))
c('fold: reset',w(H,'set d 0; if {[HTTP::host] eq "a"} { set d 1 }')+w(R,'if {$d} { log local0. y }; set d 0'))
c('fold: same val',w(CA,'set v 1')+w(H,'set v 1; log local0. $v')+w(R,'if {[catch {log local0. $v}]} { reject }; set v 2'))
c('rule_init plain',w('RULE_INIT','set cfg 1; set ::cfg2 2')+w(H,'log local0. $::cfg2; if {[catch {log local0. $::cfg}]} { reject }'))
c('proc reads caller via uplevel','proc z {} { uplevel 1 { log local0. $v } }\n'+w(CA,'set v 1')+w(H,'call z'))
c('proc upvar fixed','proc z {} { upvar v x; log local0. $x }\n'+w(CA,'set v 1')+w(H,'call z'))
c('proc upvar fixed same','proc z {} { upvar v x; log local0. $x }\n'+w(H,'set v 1; call z'))
c('proc upvar nested','proc z {n} { upvar $n x; log local0. $x }\n'+w(CA,'set v 1')+w(H,'if {[catch {call z v}]} { reject }'))
c('proc upvar cond','proc z {n} { upvar $n x; return $x }\n'+w(CA,'set v 1')+w(H,'if {[call z v]} { reject }'))
c('evdisable',w(H+' priority 100','set v 1; event disable')+w(H+' priority 500','if {[info exists v]} { log local0. $v }'))
c('timing on',f'when {CA} timing on {{\n    set v 1\n}}\nwhen {H} timing on {{\n    log local0. $v\n}}\n')
c('common: catch err both',w(H,'if {[catch {set x [HTTP::uri]; log local0. $x} err]} { log local0. $err }; set z 1')+w(R,'if {[catch {set x [HTTP::status]; log local0. $x} err]} { log local0. $err }'),0)
c('common: tmp both',w(H,'set tmp 1; set tmp 2; log local0. $tmp')+w(R,'set tmp 1; if {[catch {pool $tmp}]} { reject }'),0)
c('common: tmp dead other',w(H,'set tmp 1')+w(R,'if {[catch {set tmp 5; pool $tmp}]} { reject }'),0)
c('typo W210',w(H,'log local0. $typo'),0)
c('W210 cond then later set',w(H,'log local0. $v; set v 1'),1)
c('W210 nested only',w(H,'if {[catch {pool $v}]} { reject }')+w(R,'set v 1; log local0. $v'),1)
c('later order',w(H,'log local0. $v')+w(R,'set v 1'))
c('lost W220',w(H,'set v 1; set v 2; log local0. $v')+w(R,'log local0. $v; if {[info exists v]} { reject }'),0)
if __name__=='__main__':
    m.PROC='proc p {n} { upvar 1 $n x; log local0. $x }\n'
    m.run([(k,t.replace('call z','call  z')) for k,t in L],'n1','n1')
