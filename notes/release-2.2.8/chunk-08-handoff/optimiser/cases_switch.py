C={}
L={'c1':'[concat $c]','l1':'[list a pa]','l2':'[list a pa b pb]','l3':'[list a {puts A} b pb]','l4':'[lindex [list $c] 0]','e1':'"a {puts \\$x}"','e3':'"a {puts \\\\$x}"','concat':'[concat {a {puts A} b {puts B} default {puts D}}]','list':'[list a {puts A} b {puts B} default {puts D}]','odd':'[list a {puts A} default {puts D}]','var':'$c','esc':'"a {puts \\$x} b {puts B} default {puts D}"','q':'"a {puts A} b {puts B}"','br':'{a {puts $x} b {puts B}}','bare':'a\\ {puts}','qs':'"a {puts $x} default {puts D}"','cc':'"[lindex {a} 0] {puts A} default {puts D}"'}
for k,l in L.items():
    for s in 'abz':
        for o in ('','-exact -- '):
            C[f'sw-{k}-{s}{len(o)}']=f'proc pa {{}} {{puts PA}}; proc pb {{}} {{puts PB}}\nset c {{a {{puts A}} b {{puts B}}}}\nset x 5\nswitch {o}{s} {l}\nputs end\n'
        C[f'sw-{k}-{s}p']=f'proc pa {{}} {{puts PA}}; proc pb {{}} {{puts PB}}\nproc p {{x}} {{set c {{a {{puts A}}}}; set r [switch {s} {l}]; puts <$r>}}\np 5\n'
