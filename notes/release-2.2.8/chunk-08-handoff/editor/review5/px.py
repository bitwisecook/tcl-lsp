def cn(k):
    s="incr ::g"
    for _ in range(k): s="coroutine k apply {{} {"+s+"}}"
    return s
for k in (6,12,18): 
    P[f'xcn{k}']="proc c {} {"+cn(k)+"}\nset g 1\nc\nputs $g\n"
    P[f'xacn{k}']="proc c {} {after 0 {"+cn(k)+"}}\nset g 1\nc\nputs $g\n"
    P[f'xanl{k}']="proc c {} {after 0 {lsort -command "+nestl(k)+" {a b}}}\nset g 1\nc\nputs $g\n"
    P[f'xanest{k}']="proc c {} {after 0 {"+nest(k)+"}}\nset g 1\nc\nputs $g\n"
