C={}
W={'un':'unset ::$nm','uz':'set z ::$nm; unset $z','unc':'unset -nocomplain ::$nm','up':'upvar #0 ::$nm k; puts $k','up2':'upvar #0 $nm k; puts $k','upw':'upvar #0 $nm k; incr k','unl':'upvar #0 $nm k; unset k','ls':'expr "\\[set ::$nm 7\\]"','ss':'subst "\\[set ::$nm 7\\]"','sw':'switch a [list a [list set ::$nm 7]]','swq':'switch a "a {set ::$nm 7}"','if':'if "\\[set ::$nm 7\\]" {}','swe':'switch a [list a [list unset ::$nm]]'}
for k,w in W.items():
    for r in '01':
        C[f'g-{k}-{r}']=f'proc w {{nm}} {{{w}; return {r}}}\nset g 3\nif {{[w g]}} {{puts $g}} else {{puts [info exists g]; set g 5; puts $g}}\n'
    C[f'g-{k}-f']=f'proc w {{nm}} {{{w}; return 1}}\nset g 3\nw g\nputs [info exists g]\nset g 5\nputs $g\n'
    C[f'g-{k}-p']=f'proc w {{nm}} {{{w}; return 1}}\nproc p {{}} {{global g; set g 3; if {{[w g]}} {{puts [info exists g]}} else {{puts $g}}}}\np\n'
L={'s':'subst "\\[upvar 1 $nm v\\]"','e':'expr "\\[upvar 1 $nm v\\] eq {}"','w':'switch a [list a [list upvar 1 $nm v]]','q':'switch a "a {upvar 1 $nm v}"','x':'switch -exact -- a [list b {} a [list upvar 1 $nm v]]','i':'if "\\[catch {upvar 1 $nm v}\\]==0" {}','sb':'subst {[upvar 1 $nm v]}','eb':'expr {[upvar 1 $nm v] eq {}}'}
for k,w in L.items():
    C[f'l-{k}-if']=f'proc bump {{nm}} {{{w}; incr v}}\nproc p {{}} {{set x 9; if {{[bump x]}} {{puts $x}}}}\np\n'
    C[f'l-{k}-fwd']=f'proc bump {{nm}} {{{w}; incr v}}\nproc p {{}} {{set x 9; set y [bump x]; puts $y$x}}\np\n'
    C[f'l-{k}-dead']=f'proc bump {{nm}} {{{w}; incr v}}\nproc p {{}} {{set x 9; set y [bump x]; puts $y}}\np\n'
