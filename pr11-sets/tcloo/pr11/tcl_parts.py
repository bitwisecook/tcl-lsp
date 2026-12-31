def commands(p):
    out=[''];d=0
    for l in p.splitlines(True):
        out[-1]+=l; d+=l.count('{')-l.count('}')
        if d==0: out.append('')
    return [x for x in out if x]
